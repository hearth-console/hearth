//! Client side of BathynomOS's private Wayland protocols (`protocols/wayland/`).
#![allow(
    missing_docs,
    non_upper_case_globals,
    non_camel_case_types,
    clippy::all
)]

pub mod bathynomos_shell {
    use wayland_client;
    use wayland_client::protocol::*;

    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("../../protocols/wayland/bathynomos-shell-v1.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_client_code!("../../protocols/wayland/bathynomos-shell-v1.xml");
}

pub mod bathynomos_capture {
    use wayland_client;
    use wayland_protocols::ext::image_capture_source::v1::client::*;

    pub mod __interfaces {
        use wayland_protocols::ext::image_capture_source::v1::client::__interfaces::*;
        wayland_scanner::generate_interfaces!("../../protocols/wayland/bathynomos-capture-v1.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_client_code!("../../protocols/wayland/bathynomos-capture-v1.xml");
}

pub mod bathynomos_game {
    use wayland_client;
    use wayland_protocols::xdg::shell::client::*;

    pub mod __interfaces {
        use wayland_protocols::xdg::shell::client::__interfaces::*;
        wayland_scanner::generate_interfaces!("../../protocols/wayland/bathynomos-game-v1.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_client_code!("../../protocols/wayland/bathynomos-game-v1.xml");
}
