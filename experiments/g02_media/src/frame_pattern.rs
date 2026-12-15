//! Bit-coded RGB frames used to identify frame order/count after media
//! encoding and trimming. This is fixture machinery only, not production
//! rendering.

use std::fmt;

const BACKGROUND: u8 = 128;
const BIT_ZERO: u8 = 0;
const BIT_ONE: u8 = 240;
const BIT_COUNT: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePatternError {
    InvalidDimensions,
    FrameCountTooLarge,
    BufferSizeMismatch { expected: usize, actual: usize },
    BufferOverflow,
}

impl fmt::Display for FramePatternError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDimensions => {
                f.write_str("width/height must be multiples of 8/4 and at least 16x8")
            }
            Self::FrameCountTooLarge => f.write_str("an 8-bit pattern supports at most 256 frames"),
            Self::BufferSizeMismatch { expected, actual } => {
                write!(
                    f,
                    "frame buffer size mismatch: expected {expected}, got {actual}"
                )
            }
            Self::BufferOverflow => f.write_str("frame buffer size overflowed"),
        }
    }
}

impl std::error::Error for FramePatternError {}

/// Renders `frame_count` RGB24 frames. Each frame encodes its index in the
/// top quarter of the image using 8 large black/white cells, so the frame
/// identity survives normal codec compression.
pub fn render_indexed_rgb_frames(
    frame_count: u32,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, FramePatternError> {
    validate_dimensions(width, height)?;
    if frame_count > 256 {
        return Err(FramePatternError::FrameCountTooLarge);
    }

    let frame_len = rgb_frame_len(width, height)?;
    let total_len = frame_len
        .checked_mul(frame_count as usize)
        .ok_or(FramePatternError::BufferOverflow)?;
    let mut output = Vec::with_capacity(total_len);

    for frame_number in 0..frame_count {
        let index =
            u8::try_from(frame_number).map_err(|_| FramePatternError::FrameCountTooLarge)?;
        let frame = render_indexed_rgb_frame(index, width, height)?;
        output.extend_from_slice(&frame);
    }

    Ok(output)
}

/// Decodes the frame index from one RGB24 frame.
pub fn decode_indexed_rgb_frame(
    frame: &[u8],
    width: u32,
    height: u32,
) -> Result<u8, FramePatternError> {
    validate_dimensions(width, height)?;
    let expected = rgb_frame_len(width, height)?;
    if frame.len() != expected {
        return Err(FramePatternError::BufferSizeMismatch {
            expected,
            actual: frame.len(),
        });
    }

    let block_width = width / BIT_COUNT;
    let block_height = height / 4;
    let mut index = 0_u8;

    for bit in 0..BIT_COUNT {
        let x = bit * block_width + block_width / 2;
        let y = block_height / 2;
        let offset = pixel_offset(x, y, width);
        let luminance = (u16::from(frame[offset])
            + u16::from(frame[offset + 1])
            + u16::from(frame[offset + 2]))
            / 3;
        if luminance > 127 {
            index |= 1 << bit;
        }
    }

    Ok(index)
}

fn render_indexed_rgb_frame(
    index: u8,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, FramePatternError> {
    validate_dimensions(width, height)?;
    let block_width = width / BIT_COUNT;
    let block_height = height / 4;
    let mut frame = vec![0_u8; rgb_frame_len(width, height)?];

    for y in 0..height {
        for x in 0..width {
            let value = if y < block_height {
                let bit = (x / block_width) as u8;
                if ((index >> bit) & 1) == 1 {
                    BIT_ONE
                } else {
                    BIT_ZERO
                }
            } else {
                BACKGROUND
            };

            let offset = pixel_offset(x, y, width);
            frame[offset] = value;
            frame[offset + 1] = value;
            frame[offset + 2] = value;
        }
    }

    Ok(frame)
}

fn validate_dimensions(width: u32, height: u32) -> Result<(), FramePatternError> {
    if width < 16 || height < 8 || !width.is_multiple_of(BIT_COUNT) || !height.is_multiple_of(4) {
        return Err(FramePatternError::InvalidDimensions);
    }
    Ok(())
}

fn rgb_frame_len(width: u32, height: u32) -> Result<usize, FramePatternError> {
    let pixels = usize::try_from(width)
        .ok()
        .and_then(|value| value.checked_mul(usize::try_from(height).ok()?))
        .ok_or(FramePatternError::BufferOverflow)?;
    pixels
        .checked_mul(3)
        .ok_or(FramePatternError::BufferOverflow)
}

fn pixel_offset(x: u32, y: u32, width: u32) -> usize {
    (y as usize * width as usize + x as usize) * 3
}
