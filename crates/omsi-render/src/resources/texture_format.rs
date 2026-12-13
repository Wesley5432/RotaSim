//! A prepared texture's format on the GPU: BC, ETC2 and ASTC blocks as they are
//! where the device takes them, RGBA otherwise.

/// The wgpu format a prepared texture uploads as (sRGB, as the pictures are).
pub(super) fn wgpu_format(format: omsi_texture::PixelFormat) -> wgpu::TextureFormat {
    use omsi_texture::PixelFormat;
    match format {
        PixelFormat::Rgba8 => wgpu::TextureFormat::Rgba8UnormSrgb,
        PixelFormat::Bc1 => wgpu::TextureFormat::Bc1RgbaUnormSrgb,
        PixelFormat::Bc2 => wgpu::TextureFormat::Bc2RgbaUnormSrgb,
        PixelFormat::Bc3 => wgpu::TextureFormat::Bc3RgbaUnormSrgb,
        PixelFormat::Bc7 => wgpu::TextureFormat::Bc7RgbaUnormSrgb,
        PixelFormat::Etc2Rgb => wgpu::TextureFormat::Etc2Rgb8UnormSrgb,
        PixelFormat::Etc2Rgba8 => wgpu::TextureFormat::Etc2Rgba8UnormSrgb,
        PixelFormat::Astc(bw, bh) => wgpu::TextureFormat::Astc {
            block: match (bw, bh) {
                (4, 4) => wgpu::AstcBlock::B4x4,
                (5, 4) => wgpu::AstcBlock::B5x4,
                (5, 5) => wgpu::AstcBlock::B5x5,
                (6, 5) => wgpu::AstcBlock::B6x5,
                (6, 6) => wgpu::AstcBlock::B6x6,
                (8, 5) => wgpu::AstcBlock::B8x5,
                (8, 6) => wgpu::AstcBlock::B8x6,
                (8, 8) => wgpu::AstcBlock::B8x8,
                (10, 5) => wgpu::AstcBlock::B10x5,
                (10, 6) => wgpu::AstcBlock::B10x6,
                (10, 8) => wgpu::AstcBlock::B10x8,
                (10, 10) => wgpu::AstcBlock::B10x10,
                (12, 10) => wgpu::AstcBlock::B12x10,
                _ => wgpu::AstcBlock::B12x12,
            },
            channel: wgpu::AstcChannel::UnormSrgb,
        },
    }
}

/// Whether this device takes a texture's blocks as they are: the format's
/// feature, and sides that are whole blocks (else it is decoded to RGBA).
pub(super) fn blocks_taken(device: &wgpu::Device, format: omsi_texture::PixelFormat, w: u32, h: u32) -> bool {
    use omsi_texture::PixelFormat;
    let feature = match format {
        PixelFormat::Rgba8 => return true,
        PixelFormat::Bc1 | PixelFormat::Bc2 | PixelFormat::Bc3 | PixelFormat::Bc7 => {
            wgpu::Features::TEXTURE_COMPRESSION_BC
        }
        PixelFormat::Etc2Rgb | PixelFormat::Etc2Rgba8 => wgpu::Features::TEXTURE_COMPRESSION_ETC2,
        PixelFormat::Astc(..) => wgpu::Features::TEXTURE_COMPRESSION_ASTC,
    };
    let (bw, bh) = format.block_size();
    device.features().contains(feature) && w % bw == 0 && h % bh == 0
}

