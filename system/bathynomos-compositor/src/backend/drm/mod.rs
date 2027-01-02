//! DRM/KMS backend: the GPU that drives the seat's displays, its connectors and its input
//! devices.
//!
//! The seat is taken through libseat (logind), so the compositor runs
//! unprivileged in the user's session. Every display enabled at startup is
//! configured, panel orientation included, before `Drm::new` returns,
//! which is before the Wayland socket exists. Keyboards, touch screens, mice
//! and the tablet mode switch are read through libinput; a mouse does nothing
//! but in a program with a pointer (ADR 0056), where InputPlumber's virtual one
//! is a stick of a controller. System keys (volume, mute, brightness, power)
//! and Super are taken from the keyboard stream and sent to the shell.

mod connector;
mod gamepads;
mod gles;

use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::allocator::format::FormatSet;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::drm::compositor::{FrameFlags, PrimaryPlaneElement};
use smithay::backend::drm::exporter::gbm::GbmFramebufferExporter;
use smithay::backend::drm::output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements};
use smithay::backend::drm::{
    DrmDevice, DrmDeviceFd, DrmEvent, DrmEventTime as Time, DrmNode, NodeType,
};
use smithay::backend::egl::EGLDevice;
use smithay::backend::input::{
    AbsolutePositionEvent, Event, InputEvent, KeyboardKeyEvent, PointerButtonEvent,
    PointerMotionEvent, SwitchState, SwitchToggleEvent, TouchSlot,
};
use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use smithay::backend::renderer::element::utils::select_dmabuf_feedback;
use smithay::backend::renderer::element::{
    RenderElementStates, default_primary_scanout_output_compare,
};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::{Color32F, ImportDma};
use smithay::backend::session::libseat::LibSeatSession;
use smithay::backend::session::{Event as SessionEvent, Session};
use smithay::backend::udev::{self, UdevBackend, UdevEvent};
use smithay::desktop::utils::{
    surface_primary_scanout_output, update_surface_primary_scanout_output,
};
use smithay::output::{Mode, Output, PhysicalProperties, Scale};
use smithay::reexports::calloop::RegistrationToken;
use smithay::reexports::drm::control::{Device as ControlDevice, ModeTypeFlags};
use smithay::reexports::drm::control::{connector as kms, crtc};
use smithay::reexports::input::event::switch::Switch;
use smithay::reexports::input::event::touch::TouchEventSlot;
use smithay::reexports::input::{AccelProfile, DeviceCapability, Libinput};
use smithay::reexports::rustix::fs::OFlags;
use smithay::reexports::udev::{Device, DeviceType, Enumerator};
use smithay::reexports::wayland_protocols::wp::linux_dmabuf::zv1::server as linux_dmabuf;
use smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{DeviceFd, Logical, Point, Raw};
use smithay::wayland::dmabuf::{DmabufFeedback, DmabufFeedbackBuilder, DmabufGlobal, get_dmabuf};

use self::gamepads::Gamepads;
use crate::backend::{Backend, RenderOutcome, shared_memory};
use crate::capture::{Drawn, GpuBuffers, Request};
use crate::displays::{Description, DisplayDriver};
use crate::input::keyboards::key_device_facts;
use crate::layout::Layer;
use crate::orientation::PanelOrientation;
use crate::retained::{Snapshots, ToplevelId};
use crate::scene::{self, BG_BASE, OutputRenderElements};
use crate::state::{Bathynomos, FrameId, State};

/// Scan-out formats, in order of preference.
const COLOR_FORMATS: [Fourcc; 2] = [Fourcc::Xrgb8888, Fourcc::Argb8888];

/// The primary plane may show a client's buffer in any format it accepts, not
/// only in the one the compositor draws in: a game's buffer rarely has the
/// modifier the compositor chose.
const FRAME_FLAGS: FrameFlags =
    FrameFlags::DEFAULT.union(FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT_ANY);
/// Formats of the pictures that are captured, which have no transparency.
const CAPTURE_FORMATS: [Fourcc; 2] = [Fourcc::Xrgb8888, Fourcc::Xbgr8888];

type OutputManager = DrmOutputManager<
    GbmAllocator<DrmDeviceFd>,
    GbmFramebufferExporter<DrmDeviceFd>,
    FrameId,
    DrmDeviceFd,
>;
type GpuOutput =
    DrmOutput<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, FrameId, DrmDeviceFd>;

pub use gles::Readback;

pub struct Drm {
    session: LibSeatSession,
    libinput: Libinput,
    /// The GPU that drives the displays, the only one BathynomOS opens.
    node: DrmNode,
    gpu: Option<Box<Gpu>>,
    gamepads: Gamepads,
}

/// An opened GPU: its KMS device, renderer and lit connectors.
struct Gpu {
    /// Its name in sysfs, such as `card0`.
    card: String,
    outputs: OutputManager,
    renderer: GlesRenderer,
    /// The node clients render with.
    render_node: DrmNode,
    /// The connectors with a display, as of the last scan.
    connected: Vec<Connector>,
    /// The enabled displays.
    surfaces: HashMap<crtc::Handle, Surface>,
    /// Those disabled while another session had the display, whose CRTCs
    /// can only be turned off once it is back.
    retired: Vec<Surface>,
    dmabuf_global: DmabufGlobal,
    /// What `dmabuf_global` tells a client that asks which buffers to
    /// allocate.
    default_feedback: DmabufFeedback,
    /// The same for the capture clients.
    capture_global: DmabufGlobal,
    /// The buffers that captures are drawn to.
    capture_buffers: Arc<GpuBuffers>,
    notifier: RegistrationToken,
    /// Snapshots of the shell's home toplevels, whose textures belong to
    /// this renderer and go with it.
    snapshots: Snapshots<GlesRenderer>,
}

/// A connector and the display on it.
struct Connector {
    info: kms::Info,
    /// None when the display has given none yet.
    edid: Option<Vec<u8>>,
}

/// Whether the display of a connector is to be taken for another one, from
/// the EDIDs of two scans. A display in standby may give none for a while,
/// which tells nothing; the first EDID of one that gave none brings its modes
/// and identity.
fn is_swapped(before: Option<&[u8]>, now: Option<&[u8]>) -> bool {
    now.is_some() && before != now
}

/// A connector driven by a CRTC.
struct Surface {
    output: Output,
    drm_output: GpuOutput,
    /// False while the CRTC is to be off, at output level 0.
    on: bool,
    /// None when the planes' formats could not be described; clients then
    /// keep the global default feedback.
    feedback: Option<SurfaceFeedback>,
}

/// The dmabuf feedback sent to the surfaces shown on one output: `scanout`
/// to those the CRTC's planes show directly, so their clients allocate
/// buffers the planes accept; `render` to the others. `render` is the
/// default feedback itself and not an equal one, which would be compared
/// with it format by format at each frame.
struct SurfaceFeedback {
    render: DmabufFeedback,
    scanout: DmabufFeedback,
}

/// The GPU that drives the displays of `seat`: the one the firmware started with, else the
/// first, among those that have connectors. On many ARM chips the display engine and the
/// part that draws are two devices, and the second has none.
fn display_gpu(seat: &str) -> anyhow::Result<PathBuf> {
    for gpu in udev::primary_gpu(seat)?
        .into_iter()
        .chain(udev::all_gpus(seat)?)
    {
        if has_connectors(&gpu)
            .with_context(|| format!("cannot look for the connectors of {}", gpu.display()))?
        {
            return Ok(gpu);
        }
    }
    anyhow::bail!("no GPU of {seat} has connectors")
}

fn has_connectors(gpu: &Path) -> std::io::Result<bool> {
    Ok(!connectors(gpu)?.is_empty())
}

/// Whether a display may be on `gpu`. The kernel does not know before it has first looked.
fn may_have_display(gpu: &Path) -> std::io::Result<bool> {
    Ok(connectors(gpu)?.iter().any(|connector| {
        connector
            .attribute_value("status")
            .is_some_and(|status| status != "disconnected")
    }))
}

fn connectors(gpu: &Path) -> std::io::Result<Vec<Device>> {
    let device = Device::from_devnum(DeviceType::Character, std::fs::metadata(gpu)?.rdev())?;
    let mut connectors = Enumerator::new()?;
    connectors.match_parent(&device)?;
    connectors.match_subsystem("drm")?;
    connectors.match_property("DEVTYPE", "drm_connector")?;
    Ok(connectors.scan_devices()?.collect())
}

impl Drm {
    /// Takes the seat, opens the GPU that drives its displays and lights its displays.
    pub fn new(bathynomos: &mut Bathynomos) -> anyhow::Result<Drm> {
        let (session, session_notifier) =
            LibSeatSession::new().context("cannot take the seat through libseat")?;
        let seat = session.seat();

        let path = display_gpu(&seat)?;
        let node = DrmNode::from_path(&path)
            .with_context(|| format!("{} is not a DRM node", path.display()))?;

        let mut libinput = Libinput::new_with_udev(LibinputSessionInterface::from(session.clone()));
        libinput
            .udev_assign_seat(&seat)
            .map_err(|()| anyhow::anyhow!("libinput cannot assign {seat}"))?;

        let mut drm = Drm {
            session,
            libinput: libinput.clone(),
            node,
            gpu: None,
            gamepads: Gamepads::default(),
        };

        let udev = UdevBackend::new(&seat).context("cannot watch udev")?;
        for (device_id, path) in udev.device_list() {
            if device_id == node.dev_id() {
                drm.gpu_added(bathynomos, path)?;
            }
        }
        let gpu = drm
            .gpu
            .as_ref()
            .with_context(|| format!("the GPU {} is not on {seat}", path.display()))?;
        let connected = gpu.connected.len();
        anyhow::ensure!(
            connected == 0 || !gpu.surfaces.is_empty(),
            "none of the {connected} connected displays could be driven"
        );

        let loop_handle = bathynomos.loop_handle.clone();
        gamepads::watch(&loop_handle)?;
        loop_handle
            .insert_source(udev, |event, _, state| {
                let State {
                    bathynomos,
                    backend,
                    ..
                } = state;
                if let Backend::Drm(drm) = backend {
                    drm.udev_event(bathynomos, event);
                }
            })
            .map_err(|e| e.error)?;
        loop_handle
            .insert_source(session_notifier, |event, _, state| {
                if matches!(event, SessionEvent::PauseSession) {
                    state.cancel_touches();
                }
                let State {
                    bathynomos,
                    backend,
                    ..
                } = state;
                if let Backend::Drm(drm) = backend {
                    drm.session_event(bathynomos, event);
                }
            })
            .map_err(|e| e.error)?;
        loop_handle
            .insert_source(LibinputInputBackend::new(libinput), |event, _, state| {
                input_event(state, event);
            })
            .map_err(|e| e.error)?;

        Ok(drm)
    }

    pub fn is_active(&self) -> bool {
        self.session.is_active()
    }

    pub fn render(
        &mut self,
        bathynomos: &mut Bathynomos,
        output: &Output,
        frame: FrameId,
        layers: &[Layer],
        now: Instant,
    ) -> anyhow::Result<RenderOutcome> {
        if !self.is_active() {
            return Ok(RenderOutcome::Inactive);
        }
        let gpu = self.gpu.as_mut().context("no GPU")?;
        let surface = gpu
            .surfaces
            .values_mut()
            .find(|s| &s.output == output)
            .context("render requested for an unknown output")?;
        let elements = scene::output_elements(
            &mut gpu.renderer,
            bathynomos,
            output,
            layers,
            &gpu.snapshots,
            now,
        )?;

        let result = surface
            .drm_output
            .render_frame(&mut gpu.renderer, &elements, BG_BASE, FRAME_FLAGS)
            .context("cannot render a frame")?;
        let is_empty = result.is_empty;
        if let Some(feedback) = &surface.feedback {
            send_feedback(bathynomos, output, layers, &result.states, feedback);
        }
        if is_empty {
            return Ok(RenderOutcome::NoDamage);
        }
        // The kernel waits for the end of the drawing by itself only if the renderer
        // and the display driver both support fences. Software rendering does not.
        if result.needs_sync()
            && let PrimaryPlaneElement::Swapchain(element) = &result.primary_element
        {
            element
                .sync
                .wait()
                .context("cannot wait for the end of the drawing")?;
        }
        surface
            .drm_output
            .queue_frame(frame)
            .context("cannot queue a frame")?;
        Ok(RenderOutcome::Submitted)
    }

    pub fn snapshot(&mut self, id: ToplevelId, root: &WlSurface, origin: Point<i32, Logical>) {
        if let Some(gpu) = &mut self.gpu {
            gpu.snapshots.take(&mut gpu.renderer, id, root, origin);
        }
    }

    pub fn holds_snapshot(&self, id: ToplevelId) -> bool {
        self.gpu.as_ref().is_some_and(|gpu| gpu.snapshots.holds(id))
    }

    pub fn retain_snapshots(&mut self, wanted: impl Fn(ToplevelId) -> bool) {
        if let Some(gpu) = &mut self.gpu {
            gpu.snapshots.retain(wanted);
        }
    }

    /// Turns the CRTC of `output` off (DPMS off, planes disabled, pending
    /// frame dropped) or prepares it to be lit again: the next queued frame
    /// enables it, and its buffers are reset so that frame is drawn whole
    /// (unverified: level 3 exercises DPMS).
    pub fn set_output_power(&mut self, output: &Output, on: bool) -> anyhow::Result<()> {
        let gpu = self.gpu.as_mut().context("no GPU")?;
        let surface = gpu
            .surfaces
            .values_mut()
            .find(|s| &s.output == output)
            .context("unknown output")?;
        if on {
            surface.drm_output.reset_buffers();
        } else if self.session.is_active() {
            surface
                .drm_output
                .with_compositor(|compositor| compositor.clear())
                .context("cannot turn the CRTC off")?;
        }
        surface.on = on;
        Ok(())
    }

    pub fn import_dmabuf(&mut self, dmabuf: &Dmabuf) -> bool {
        self.gpu
            .as_mut()
            .is_some_and(|gpu| gpu.renderer.import_dmabuf(dmabuf, None).is_ok())
    }

    pub fn capture_buffers(&self) -> Option<Arc<GpuBuffers>> {
        self.gpu
            .as_ref()
            .map(|gpu| Arc::clone(&gpu.capture_buffers))
    }

    /// Has the GPU draw a picture of the game to `buffer`.
    pub fn capture(
        &mut self,
        bathynomos: &Bathynomos,
        mut request: Request<'_>,
        buffer: &WlBuffer,
    ) -> anyhow::Result<Drawn> {
        let gpu = self.gpu.as_mut().context("no GPU")?;
        let elements =
            scene::game_elements(&mut gpu.renderer, bathynomos, request.game, request.size);
        let target = get_dmabuf(buffer).ok().cloned();
        gles::capture(&mut gpu.renderer, &mut request, &elements, target)
    }

    pub fn read_back(&mut self, readback: &Readback, buffer: &WlBuffer) -> anyhow::Result<()> {
        let gpu = self.gpu.as_mut().context("no GPU")?;
        shared_memory::write(buffer, gles::pixels(&mut gpu.renderer, readback)?)
    }

    fn udev_event(&mut self, bathynomos: &mut Bathynomos, event: UdevEvent) {
        match event {
            UdevEvent::Added { .. } => {}
            UdevEvent::Changed { device_id } => {
                if device_id == self.node.dev_id() {
                    self.scan_connectors(bathynomos);
                }
            }
            UdevEvent::Removed { device_id } => {
                if device_id == self.node.dev_id() {
                    self.gpu_removed(bathynomos);
                }
            }
        }
        self.leave_dark_gpu(bathynomos);
    }

    /// Ends the process if it shows nothing and another GPU is the one to open, as when a
    /// driver takes the place of the firmware's framebuffer late. The next process opens it,
    /// and clients start again with it: those that run draw with the GPU they were told of
    /// (ADR 0080).
    fn leave_dark_gpu(&self, bathynomos: &Bathynomos) {
        if self
            .gpu
            .as_ref()
            .is_some_and(|gpu| !gpu.connected.is_empty())
        {
            return;
        }
        match self.gpu_to_open() {
            Ok(Some(path)) => {
                tracing::warn!(device = %path.display(), "no display here, leaving for another GPU");
                bathynomos.stop();
            }
            Ok(None) => {}
            Err(error) => tracing::info!("no GPU to open: {error:#}"),
        }
    }

    /// The GPU that drives the displays, unless the open one is to stay: it is that
    /// GPU, or that GPU has no display either.
    fn gpu_to_open(&self) -> anyhow::Result<Option<PathBuf>> {
        let path = display_gpu(&self.session.seat())?;
        let stays = self.gpu.is_some()
            && (DrmNode::from_path(&path)? == self.node || !may_have_display(&path)?);
        Ok((!stays).then_some(path))
    }

    fn session_event(&mut self, bathynomos: &mut Bathynomos, event: SessionEvent) {
        match event {
            SessionEvent::PauseSession => {
                tracing::info!("session paused");
                self.libinput.suspend();
                if let Some(gpu) = &mut self.gpu {
                    gpu.outputs.pause();
                    for surface in gpu.surfaces.values() {
                        bathynomos.abandon_frame(&surface.output);
                    }
                }
            }
            SessionEvent::ActivateSession => {
                tracing::info!("session resumed");
                if self.libinput.resume().is_err() {
                    tracing::error!("libinput cannot resume: input devices stay unavailable");
                }
                let Some(gpu) = &mut self.gpu else {
                    return;
                };
                if let Err(error) = gpu.outputs.activate(false) {
                    tracing::error!(%error, "cannot reactivate the GPU");
                }
                for surface in gpu.surfaces.values() {
                    surface.drm_output.reset_buffers();
                }
                gpu.retired.clear();
                gpu.keep_dark_outputs_off();
                self.scan_connectors(bathynomos);
                self.leave_dark_gpu(bathynomos);
                bathynomos.queue_redraw_all();
            }
        }
    }

    fn gpu_added(&mut self, bathynomos: &mut Bathynomos, path: &Path) -> anyhow::Result<()> {
        let fd = self
            .session
            .open(
                path,
                OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
            )
            .with_context(|| format!("cannot open {}", path.display()))?;
        let fd = DrmDeviceFd::new(DeviceFd::from(fd));
        let (device, notifier) =
            DrmDevice::new(fd.clone(), false).context("cannot initialize KMS")?;
        let gbm = GbmDevice::new(fd).context("cannot initialize GBM")?;
        let renderer = gles::renderer(&gbm)?;
        let render_formats = renderer.egl_context().dmabuf_render_formats().clone();

        let render_node = render_node(&renderer).unwrap_or_else(|| {
            match self.node.node_with_type(NodeType::Render) {
                Some(Ok(node)) => node,
                _ => self.node,
            }
        });
        let default_feedback =
            DmabufFeedbackBuilder::new(render_node.dev_id(), renderer.dmabuf_formats())
                .build()
                .context("cannot describe the dmabuf formats")?;
        let dmabuf_global = bathynomos
            .dmabuf_state
            .create_global_with_default_feedback::<State>(
                &bathynomos.display_handle,
                &default_feedback,
            );

        let capture_global = bathynomos
            .dmabuf_state
            .create_global_with_default_feedback::<State>(
                &bathynomos.capture_display,
                &default_feedback,
            );
        let capture_buffers = Arc::new(GpuBuffers {
            device: render_node.dev_id(),
            formats: render_formats
                .iter()
                .filter(|format| CAPTURE_FORMATS.contains(&format.code))
                .copied()
                .collect(),
        });

        let card = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let node = self.node;
        let notifier = bathynomos
            .loop_handle
            .insert_source(notifier, move |event, metadata, state| {
                let State {
                    bathynomos,
                    backend,
                    ..
                } = state;
                let Backend::Drm(drm) = backend else {
                    return;
                };
                match event {
                    DrmEvent::VBlank(crtc) => {
                        let time = match metadata.as_ref().map(|metadata| metadata.time) {
                            Some(Time::Monotonic(time)) => time,
                            Some(Time::Realtime(_)) | None => bathynomos.clock.now().into(),
                        };
                        drm.vblank(bathynomos, crtc, time);
                    }
                    DrmEvent::Error(error) => tracing::error!(%error, "KMS error"),
                }
            })
            .map_err(|e| e.error)?;

        let outputs = OutputManager::new(
            device,
            GbmAllocator::new(
                gbm.clone(),
                GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
            ),
            GbmFramebufferExporter::new(gbm.clone(), Some(node)),
            Some(gbm),
            COLOR_FORMATS,
            render_formats,
        );
        self.gpu = Some(Box::new(Gpu {
            card,
            outputs,
            renderer,
            render_node,
            connected: Vec::new(),
            surfaces: HashMap::new(),
            retired: Vec::new(),
            dmabuf_global,
            default_feedback,
            capture_global,
            capture_buffers,
            notifier,
            snapshots: Snapshots::default(),
        }));
        tracing::info!(device = %path.display(), "GPU opened");
        self.scan_connectors(bathynomos);
        Ok(())
    }

    fn gpu_removed(&mut self, bathynomos: &mut Bathynomos) {
        let Some(gpu) = self.gpu.take() else {
            return;
        };
        let gone: Vec<String> = gpu
            .connected
            .iter()
            .map(|c| connector::name(&c.info))
            .collect();
        bathynomos.displays_changed(self, &gone, Vec::new());
        bathynomos
            .dmabuf_state
            .destroy_global::<State>(&bathynomos.display_handle, gpu.dmabuf_global);
        bathynomos
            .dmabuf_state
            .destroy_global::<State>(&bathynomos.capture_display, gpu.capture_global);
        bathynomos.loop_handle.remove(gpu.notifier);
        tracing::info!("GPU removed");
    }

    /// Reports the displays that came and went since the last scan. A scan
    /// that finds none still has the core light one if it has none lit.
    /// While another session has the display, connectors cannot be lit;
    /// resuming scans them.
    fn scan_connectors(&mut self, bathynomos: &mut Bathynomos) {
        if !self.is_active() {
            return;
        }
        let Some(gpu) = &mut self.gpu else {
            return;
        };
        let device = gpu.outputs.device();
        let connected = match connector::connected(device) {
            Ok(connected) => connected,
            Err(error) => {
                tracing::error!("{error:#}");
                return;
            }
        };
        let connected: Vec<Connector> = connected
            .into_iter()
            .map(|info| {
                let edid = connector::edid(device, info.handle()).unwrap_or_else(|error| {
                    tracing::warn!("{}: {error:#}", connector::name(&info));
                    None
                });
                Connector { info, edid }
            })
            .collect();
        let mut before = std::mem::take(&mut gpu.connected);
        let mut gone = Vec::new();
        let mut new = Vec::new();
        for mut connector in connected {
            let known = before
                .iter()
                .position(|b| b.info.handle() == connector.info.handle())
                .map(|index| before.swap_remove(index));
            match known {
                Some(known) if !is_swapped(known.edid.as_deref(), connector.edid.as_deref()) => {
                    if connector.edid.is_none() {
                        connector = known;
                    }
                }
                known => {
                    gone.extend(known);
                    new.push(connector::describe(
                        &gpu.card,
                        &connector.info,
                        connector.edid.as_deref(),
                    ));
                }
            }
            gpu.connected.push(connector);
        }
        gone.extend(before);
        let gone: Vec<String> = gone.iter().map(|c| connector::name(&c.info)).collect();
        bathynomos.displays_changed(self, &gone, new);
    }

    /// Follows a vertical blank of `crtc` at `time` of `CLOCK_MONOTONIC`.
    fn vblank(&mut self, bathynomos: &mut Bathynomos, crtc: crtc::Handle, time: Duration) {
        let Some(surface) = self
            .gpu
            .as_mut()
            .and_then(|gpu| gpu.surfaces.get_mut(&crtc))
        else {
            return;
        };
        match surface.drm_output.frame_submitted() {
            Ok(Some(frame)) => bathynomos.frame_done(&surface.output, frame, Some(time)),
            Ok(None) => tracing::debug!(
                output = surface.output.name(),
                "vertical blank of a frame queued by smithay"
            ),
            Err(error) => {
                if let Some(frame) = bathynomos.pending_frame(&surface.output) {
                    let error = anyhow::Error::new(error).context("the frame was not presented");
                    bathynomos.frame_failed(&surface.output, frame, &error);
                }
            }
        }
    }
}

impl DisplayDriver for Drm {
    fn enable(
        &mut self,
        bathynomos: &mut Bathynomos,
        display: &Description,
        dark: bool,
    ) -> anyhow::Result<Output> {
        anyhow::ensure!(self.is_active(), "another session has the display");
        let gpu = self.gpu.as_mut().context("no GPU")?;
        gpu.enable(bathynomos, display, dark)
    }

    /// Dropping the surface turns its CRTC off and frees it, but only while
    /// the session is active.
    fn disable(&mut self, output: &Output) {
        let active = self.is_active();
        if let Some(gpu) = &mut self.gpu {
            let disabled = gpu.surfaces.extract_if(|_, s| s.output == *output);
            let disabled: Vec<Surface> = disabled.map(|(_, surface)| surface).collect();
            if !active {
                gpu.retired.extend(disabled);
            }
        }
    }
}

/// The node of the GPU that `renderer` draws with. It is not always that of the card that drives
/// the displays: on many ARM chips they are two devices, and only the GPU can render.
fn render_node(renderer: &GlesRenderer) -> Option<DrmNode> {
    EGLDevice::device_for_display(renderer.egl_context().display())
        .and_then(|device| device.try_get_render_node())
        .inspect_err(|error| tracing::debug!(%error, "EGL names no render node"))
        .ok()
        .flatten()
}

impl Gpu {
    /// Feedback for the surfaces shown through `drm_output`: the scan-out
    /// tranche lists the formats both its planes and the renderer accept.
    fn surface_feedback(&self, drm_output: &GpuOutput) -> anyhow::Result<SurfaceFeedback> {
        let render_formats = self.renderer.dmabuf_formats();
        let (scanout_device, plane_formats) = drm_output.with_compositor(|compositor| {
            let surface = compositor.surface();
            let planes = surface.planes();
            let formats: FormatSet = planes
                .primary
                .iter()
                .chain(&planes.overlay)
                .flat_map(|plane| plane.formats.iter().copied())
                .filter(|format| render_formats.contains(format))
                .collect();
            (surface.device_fd().dev_id(), formats)
        });
        let scanout_device = scanout_device.context("cannot identify the KMS device")?;
        let scanout = DmabufFeedbackBuilder::new(self.render_node.dev_id(), render_formats)
            .add_preference_tranche(
                scanout_device,
                Some(linux_dmabuf::zwp_linux_dmabuf_feedback_v1::TrancheFlags::Scanout),
                plane_formats,
            )
            .build()
            .context("cannot describe the scan-out formats")?;
        Ok(SurfaceFeedback {
            render: self.default_feedback.clone(),
            scanout,
        })
    }

    /// Clears the CRTC of every output that is off. Smithay commits a frame
    /// on every CRTC to fit a new one, an output that is off included, and
    /// a resumed session finds the display as the previous DRM master left
    /// it, so this runs after each of those.
    fn keep_dark_outputs_off(&self) {
        for surface in self.surfaces.values().filter(|s| !s.on) {
            if let Err(error) = surface.drm_output.with_compositor(|c| c.clear()) {
                let output = surface.output.name();
                tracing::error!(output, %error, "cannot keep the output off");
            }
        }
    }

    /// A CRTC smithay has no compositor for that can drive `connector`: the
    /// one that drives it already, else the first. Smithay keeps the
    /// compositor of an output whose first frame failed, and refuses its
    /// CRTC from then on.
    fn free_crtc(&mut self, connector: &kms::Info) -> anyhow::Result<crtc::Handle> {
        let used: Vec<crtc::Handle> = self
            .outputs
            .with_compositors(|compositors| compositors.keys().copied().collect());
        let device = self.outputs.device();
        let is_free = |crtc: &crtc::Handle| !used.contains(crtc);
        let current = connector
            .current_encoder()
            .and_then(|encoder| device.get_encoder(encoder).ok()?.crtc())
            .filter(is_free);
        if let Some(crtc) = current {
            return Ok(crtc);
        }
        let resources = device.resource_handles().context("cannot list the CRTCs")?;
        connector
            .encoders()
            .iter()
            .filter_map(|&encoder| device.get_encoder(encoder).ok())
            .flat_map(|encoder| resources.filter_crtcs(encoder.possible_crtcs()))
            .find(is_free)
            .context("no CRTC is free for it")
    }

    fn enable(
        &mut self,
        bathynomos: &mut Bathynomos,
        display: &Description,
        dark: bool,
    ) -> anyhow::Result<Output> {
        let name = &display.connector;
        let info = self
            .connected
            .iter()
            .map(|c| &c.info)
            .find(|info| connector::name(info) == *name)
            .with_context(|| format!("no display on {name}"))?
            .clone();
        let crtc = self.free_crtc(&info)?;
        let drm_mode = info
            .modes()
            .iter()
            .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
            .or_else(|| info.modes().first())
            .copied()
            .with_context(|| format!("{name} reports no mode"))?;
        let orientation = connector::panel_orientation(self.outputs.device(), info.handle())
            .unwrap_or_else(|error| {
                tracing::warn!("{name}: {error:#}; showing it upright");
                PanelOrientation::Normal
            });

        let (width_mm, height_mm) = info.size().unwrap_or((0, 0));
        let (make, model) = match &display.identity {
            Some(identity) => (identity.make.clone(), identity.model.clone()),
            None => ("Unknown".to_owned(), "Unknown".to_owned()),
        };
        let output = Output::new(
            name.clone(),
            PhysicalProperties {
                size: (width_mm as i32, height_mm as i32).into(),
                subpixel: connector::subpixel(info.subpixel()),
                make,
                model,
            },
        );
        let mode = Mode::from(drm_mode);
        output.add_mode(mode);
        output.set_preferred(mode);
        output.change_current_state(
            Some(mode),
            Some(orientation.transform()),
            Some(Scale::Integer(1)),
            None,
        );

        // Smithay commits a first frame on the new CRTC, and, to fit it in
        // the bandwidth, may commit a frame over every CRTC. Each output
        // that is on gets the elements its next frame is built from, so such
        // a commit shows the picture it already shows, and the new CRTC gets
        // the standby fill, or black when it is to be off. An output lit
        // earlier in the same change keeps the standby fill until it has a
        // place in the layout. The others, which are off, are committed black.
        let now = Instant::now();
        let mut standby =
            DrmOutputRenderElements::<GlesRenderer, OutputRenderElements<GlesRenderer>>::new();
        for (&lit, surface) in self.surfaces.iter().filter(|(_, s)| s.on) {
            if !bathynomos.outputs().any(|o| *o == surface.output) {
                standby.add_output(&lit, BG_BASE, []);
                continue;
            }
            let layers = bathynomos.output_layers(&surface.output, now);
            let elements = scene::output_elements(
                &mut self.renderer,
                bathynomos,
                &surface.output,
                &layers,
                &self.snapshots,
                now,
            )?;
            standby.add_output(&lit, BG_BASE, elements);
        }
        let fill = if dark { Color32F::BLACK } else { BG_BASE };
        standby.add_output(&crtc, fill, []);
        let drm_output = self
            .outputs
            .initialize_output::<_, OutputRenderElements<GlesRenderer>>(
                crtc,
                drm_mode,
                &[info.handle()],
                &output,
                None,
                &mut self.renderer,
                &standby,
            );
        // Those commits drop the completions the lit outputs wait for, and
        // light the outputs that are off, black.
        for surface in self.surfaces.values() {
            bathynomos.abandon_frame(&surface.output);
            bathynomos.queue_redraw(&surface.output);
        }
        self.keep_dark_outputs_off();
        let drm_output = drm_output.with_context(|| format!("cannot drive {name}"))?;
        let feedback = self
            .surface_feedback(&drm_output)
            .inspect_err(|error| {
                tracing::warn!("{name}: {error:#}; no scan-out feedback");
            })
            .ok();
        if dark {
            drm_output
                .with_compositor(|compositor| compositor.clear())
                .with_context(|| format!("cannot turn {name} off"))?;
        }
        tracing::info!(output = name, %orientation, "connector lit");
        self.surfaces.insert(
            crtc,
            Surface {
                output: output.clone(),
                drm_output,
                on: !dark,
                feedback,
            },
        );
        Ok(output)
    }
}

/// Tells the clients shown on `output` which buffers to allocate, from
/// whether the last frame scanned their surfaces out.
fn send_feedback(
    bathynomos: &Bathynomos,
    output: &Output,
    layers: &[Layer],
    states: &RenderElementStates,
    feedback: &SurfaceFeedback,
) {
    for window in bathynomos.visible_toplevels(layers).map(|t| &t.window) {
        window.with_surfaces(|surface, data| {
            update_surface_primary_scanout_output(
                surface,
                output,
                data,
                states,
                default_primary_scanout_output_compare,
            );
        });
        window.send_dmabuf_feedback(output, surface_primary_scanout_output, |surface, _| {
            select_dmabuf_feedback(surface, states, &feedback.render, &feedback.scanout)
        });
    }
}

fn input_event(state: &mut State, event: InputEvent<LibinputInputBackend>) {
    match event {
        InputEvent::DeviceAdded { mut device } => {
            if device.has_capability(DeviceCapability::Pointer)
                && device.config_accel_is_available()
                && let Err(error) = device.config_accel_set_profile(AccelProfile::Flat)
            {
                tracing::warn!(?error, device = device.sysname(), "a mouse accelerates");
            }
            if device.has_capability(DeviceCapability::Touch) {
                state.touch_screen_added(device.sysname(), device.output_name());
            }
            if device.has_capability(DeviceCapability::Keyboard)
                && let Some(facts) = key_device_facts(device.sysname())
            {
                state.bathynomos.key_device_added(device.sysname(), facts);
            }
            if device.has_capability(DeviceCapability::Switch)
                && device.switch_has_switch(Switch::TabletMode) == Ok(true)
            {
                state.bathynomos.hinge_added(device.sysname());
            }
        }
        InputEvent::DeviceRemoved { device } => {
            state.touch_screen_removed(device.sysname());
            state.bathynomos.key_device_removed(device.sysname());
            state.bathynomos.hinge_removed(device.sysname());
        }
        InputEvent::Keyboard { event } => {
            let time_ms = Event::time_msec(&event);
            let device = Event::device(&event);
            state.keyboard_key(device.sysname(), event.key_code(), event.state(), time_ms);
        }
        InputEvent::SwitchToggle { event } => {
            if event.switch() == Some(Switch::TabletMode) {
                let folded = SwitchToggleEvent::state(&event) == SwitchState::On;
                let device = Event::device(&event);
                state.bathynomos.hinge_moved(device.sysname(), folded);
            }
        }
        InputEvent::PointerMotion { event } => {
            state.pointer_motion(event.delta(), Event::time_msec(&event));
        }
        InputEvent::PointerButton { event } => {
            let time_ms = Event::time_msec(&event);
            state.pointer_button(event.button_code(), event.state(), time_ms);
        }
        InputEvent::TouchDown { event } => {
            let device = Event::device(&event);
            let point = panel_point(&event);
            let time_ms = Event::time_msec(&event);
            state.touch_down(device.sysname(), seat_slot(&event), point, time_ms);
        }
        InputEvent::TouchMotion { event } => {
            let time_ms = Event::time_msec(&event);
            state.touch_motion(seat_slot(&event), panel_point(&event), time_ms);
        }
        InputEvent::TouchUp { event } => {
            state.touch_up(seat_slot(&event), Event::time_msec(&event));
        }
        InputEvent::TouchCancel { event } => state.touch_cancel(seat_slot(&event)),
        InputEvent::TouchFrame { .. } => state.touch_frame(),
        _ => {}
    }
}

/// The slot of a finger among those of every touch screen; the slot smithay
/// gives is only unique on one of them.
fn seat_slot(event: &impl TouchEventSlot) -> TouchSlot {
    Some(event.seat_slot()).into()
}

/// Where a touch is, from 0 to 1 across the touch screen.
fn panel_point(event: &impl AbsolutePositionEvent<LibinputInputBackend>) -> Point<f64, Raw> {
    Point::from((event.x_transformed(1), event.y_transformed(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_another_edid_tells_a_swapped_display() {
        let (first, second): (Option<&[u8]>, Option<&[u8]>) = (Some(&[1]), Some(&[2]));
        assert!(is_swapped(first, second));
        assert!(is_swapped(None, first));
        assert!(!is_swapped(first, first));
        assert!(!is_swapped(first, None));
        assert!(!is_swapped(None, None));
    }
}
