//! Server side of BathynomOS's private Wayland protocols (`protocols/wayland/`).
#![allow(
    missing_docs,
    non_upper_case_globals,
    non_camel_case_types,
    clippy::all
)]

pub mod bathynomos_shell {
    use wayland_server;
    use wayland_server::protocol::*;

    pub mod __interfaces {
        use wayland_server::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("../../protocols/wayland/bathynomos-shell-v1.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_server_code!("../../protocols/wayland/bathynomos-shell-v1.xml");
}

pub mod bathynomos_capture {
    use smithay::reexports::wayland_protocols::ext::image_capture_source::v1::server::*;
    use wayland_server;

    pub mod __interfaces {
        use smithay::reexports::wayland_protocols::ext::image_capture_source::v1::server::__interfaces::*;
        wayland_scanner::generate_interfaces!("../../protocols/wayland/bathynomos-capture-v1.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_server_code!("../../protocols/wayland/bathynomos-capture-v1.xml");
}

pub mod bathynomos_game {
    use smithay::reexports::wayland_protocols::xdg::shell::server::*;
    use wayland_server;

    pub mod __interfaces {
        use smithay::reexports::wayland_protocols::xdg::shell::server::__interfaces::*;
        wayland_scanner::generate_interfaces!("../../protocols/wayland/bathynomos-game-v1.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_server_code!("../../protocols/wayland/bathynomos-game-v1.xml");
}
