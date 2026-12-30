use hal_device::{Pointer, Position};
use slint::{
    LogicalPosition,
    platform::{PointerEventButton, WindowEvent},
};

fn position(p: Position) -> LogicalPosition {
    LogicalPosition::new(p.x, p.y)
}

pub fn window_event(pointer: Pointer) -> WindowEvent {
    match pointer {
        Pointer::Pressed(p) => WindowEvent::PointerPressed {
            position: position(p),
            button: PointerEventButton::Left,
        },
        Pointer::Moved(p) => WindowEvent::PointerMoved {
            position: position(p),
        },
        Pointer::Released(p) => WindowEvent::PointerReleased {
            position: position(p),
            button: PointerEventButton::Left,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hal_device::Calibration;

    #[test]
    fn calibrated_coordinates_match_render_rotation_without_double_rotation() {
        let c = Calibration::new((-10, 1010), (20, 2020), true).unwrap();
        assert_eq!(position(c.map(-99, 0)), LogicalPosition::new(319., 479.));
        assert_eq!(position(c.map(5000, 5000)), LogicalPosition::new(0., 0.));
        assert_eq!(
            position(c.map(500, 1020)),
            LogicalPosition::new(159.5, 239.5)
        );
        let raw = Calibration::new((-10, 1010), (20, 2020), false).unwrap();
        assert_eq!(position(raw.map(-10, 20)), LogicalPosition::new(0., 0.));
    }
}
