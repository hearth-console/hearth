//! A tone of 440 Hz, for the harness to hear.

use std::cell::{Cell, RefCell};
use std::io::Cursor;
use std::rc::Rc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use pipewire as pw;
use pw::permissions::PermissionFlags;
use pw::registry::GlobalObject;
use pw::spa;
use pw::spa::pod::Pod;
use pw::spa::utils::dict::DictRef;
use pw::stream::StreamState;
use pw::types::ObjectType;

const RATE: u32 = 48_000;
const CHANNELS: usize = 2;
const BYTES_PER_FRAME: usize = CHANNELS * size_of::<f32>();

/// A square wave of 109 samples.
const CYCLE_FRAMES: usize = 109;
const LOUDNESS: f32 = 0.12;

/// The console removes within this time what a game may not make.
const REFUSED_LIFE: Duration = Duration::from_secs(5);

/// Plays the tone, and tries to be an output and to record; returns only on a failure, or if a game can do
/// more than play.
pub fn play() -> Result<()> {
    pw::init();
    let main_loop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&main_loop, None)?;
    let core = context
        .connect_rc(None)
        .context("cannot connect to PipeWire")?;
    let excess = Rc::new(RefCell::new(None::<String>));
    let registry = core
        .get_registry()
        .context("cannot list PipeWire's objects")?;
    let _objects = registry
        .add_listener_local()
        .global({
            let (excess, main_loop) = (excess.clone(), main_loop.clone());
            move |object| {
                if !is_for_games(object) {
                    *excess.borrow_mut() = Some(format!("it is shown {object:?}"));
                    main_loop.quit();
                }
            }
        })
        .register();
    let stream = pw::stream::StreamRc::new(
        core.clone(),
        "tone",
        pw::properties::properties! {
            *pw::keys::MEDIA_TYPE => "Audio",
            *pw::keys::MEDIA_CATEGORY => "Playback",
            *pw::keys::MEDIA_ROLE => "Game",
        },
    )?;
    let _listener = stream
        .add_local_listener_with_user_data(0)
        .process(fill)
        .register()?;

    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::F32LE);
    info.set_rate(RATE);
    info.set_channels(CHANNELS as u32);
    let mut position = [0; spa::param::audio::MAX_CHANNELS];
    position[0] = spa::sys::SPA_AUDIO_CHANNEL_FL;
    position[1] = spa::sys::SPA_AUDIO_CHANNEL_FR;
    info.set_position(position);
    let format = spa::pod::serialize::PodSerializer::serialize(
        Cursor::new(Vec::new()),
        &spa::pod::Value::Object(spa::pod::Object {
            type_: spa::sys::SPA_TYPE_OBJECT_Format,
            id: spa::sys::SPA_PARAM_EnumFormat,
            properties: info.into(),
        }),
    )
    .map_err(|error| anyhow!("cannot describe the sound: {error:?}"))?
    .0
    .into_inner();
    let mut params = [Pod::from_bytes(&format).context("the description of the sound is not one")?];
    stream.connect(
        spa::utils::Direction::Output,
        None,
        pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
        &mut params,
    )?;

    // Neither may last: an output for everyone, and what records what an output plays.
    let refused = [
        refused_stream(
            &core,
            "output",
            pw::properties::properties! {
                *pw::keys::MEDIA_CLASS => "Audio/Sink",
                "priority.session" => "100000",
            },
            &mut params,
        )?,
        refused_stream(
            &core,
            "capture",
            pw::properties::properties! {
                *pw::keys::MEDIA_CLASS => "Stream/Input/Audio",
                *pw::keys::STREAM_CAPTURE_SINK => "true",
            },
            &mut params,
        )?,
    ];
    let deadline = main_loop.loop_().add_timer({
        let (excess, main_loop) = (excess.clone(), main_loop.clone());
        let removed = refused.each_ref().map(|refused| refused.removed.clone());
        move |_| {
            for (what, removed) in ["be an output", "record"].iter().zip(&removed) {
                if !removed.get() {
                    *excess.borrow_mut() = Some(format!("it can {what}"));
                    main_loop.quit();
                }
            }
        }
    });
    deadline
        .update_timer(Some(REFUSED_LIFE), None)
        .into_result()
        .context("cannot set a timer")?;
    main_loop.run();
    match excess.take() {
        Some(what) => Err(anyhow!("a game has too much of PipeWire: {what}")),
        None => Err(anyhow!("PipeWire's loop ended")),
    }
}

/// A stream that the console must remove.
struct Refused {
    _stream: pw::stream::StreamRc,
    _listener: pw::stream::StreamListener<()>,
    removed: Rc<Cell<bool>>,
}

fn refused_stream(
    core: &pw::core::CoreRc,
    name: &str,
    properties: pw::properties::PropertiesBox,
    params: &mut [&Pod],
) -> Result<Refused> {
    let stream = pw::stream::StreamRc::new(core.clone(), name, properties)?;
    let removed = Rc::new(Cell::new(false));
    let listener = stream
        .add_local_listener_with_user_data(())
        .state_changed({
            let removed = removed.clone();
            move |_, (), _, state| {
                removed.set(matches!(
                    state,
                    StreamState::Unconnected | StreamState::Error(_)
                ));
            }
        })
        .register()?;
    stream.connect(
        spa::utils::Direction::Input,
        None,
        pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
        params,
    )?;
    Ok(Refused {
        _stream: stream,
        _listener: listener,
        removed,
    })
}

/// Whether a game needs the object to play, and can do nothing more with it.
fn is_for_games(object: &GlobalObject<&DictRef>) -> bool {
    let is = |key, value| object.props.and_then(|props| props.get(key)) == Some(value);
    let listed = match object.type_ {
        ObjectType::Core | ObjectType::Port => true,
        ObjectType::Factory => is("factory.name", "client-node"),
        ObjectType::Node => is("media.class", "Audio/Sink"),
        ObjectType::Metadata => is("metadata.name", "default"),
        _ => false,
    };
    let used = matches!(object.type_, ObjectType::Core | ObjectType::Factory);
    let changed = PermissionFlags::W | PermissionFlags::M;
    listed
        && !object.permissions.intersects(changed)
        && (used || !object.permissions.contains(PermissionFlags::X))
}

/// Writes the frames that follow the first `played` ones.
fn fill(stream: &pw::stream::Stream, played: &mut usize) {
    let Some(mut buffer) = stream.dequeue_buffer() else {
        return;
    };
    let requested = usize::try_from(buffer.requested()).unwrap_or(usize::MAX);
    let Some(data) = buffer.datas_mut().first_mut() else {
        return;
    };
    let mut written = 0;
    if let Some(bytes) = data.data() {
        let wanted = if requested == 0 {
            usize::MAX
        } else {
            requested
        };
        for frame in bytes.chunks_exact_mut(BYTES_PER_FRAME).take(wanted) {
            let sample = if *played % CYCLE_FRAMES < CYCLE_FRAMES / 2 {
                LOUDNESS
            } else {
                -LOUDNESS
            };
            for channel in frame.chunks_exact_mut(size_of::<f32>()) {
                channel.copy_from_slice(&sample.to_le_bytes());
            }
            *played += 1;
            written += BYTES_PER_FRAME;
        }
    }
    let chunk = data.chunk_mut();
    *chunk.offset_mut() = 0;
    *chunk.stride_mut() = BYTES_PER_FRAME as _;
    *chunk.size_mut() = written as _;
}
