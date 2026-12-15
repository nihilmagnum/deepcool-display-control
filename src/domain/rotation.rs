use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
#[error("rotation must be 0, 90, 180 or 270 degrees, got {0}")]
pub struct RotationError(u16);

/// Поворот изображения на экране.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rotation {
    quarter_turns: u8,
}

impl Rotation {
    pub fn from_degrees(degrees: u16) -> Result<Self, RotationError> {
        if !degrees.is_multiple_of(90) || degrees >= 360 {
            return Err(RotationError(degrees));
        }
        Ok(Self { quarter_turns: (degrees / 90) as u8 })
    }

    /// Число поворотов на 90 градусов, от 0 до 3.
    pub fn quarter_turns(self) -> u8 {
        self.quarter_turns
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_right_angles_within_a_turn() {
        assert_eq!(Rotation::from_degrees(270).map(Rotation::quarter_turns), Ok(3));
        assert_eq!(Rotation::from_degrees(45), Err(RotationError(45)));
        assert_eq!(Rotation::from_degrees(360), Err(RotationError(360)));
    }
}
