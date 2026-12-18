//! The look's decodes, with libjpeg-turbo (#8964's CPU goal; 15 Dec 2026).
//!
//! On lamp-6baf the look's whole-frame decode (zune-jpeg, 1280 by 960, then
//! the nearest pixels shrunk to the detector's 320 picture) was the main
//! thread's largest cost: 4.6 points of a core with nobody in view, 6.8 with
//! a face, 23 to 27 ms a look (the looptimers diagnostic, 15 Dec 19:32). Most
//! of a look needs no pixel at the frame's own size, so:
//!
//! - **The detector's picture** ([`picture`]) is decoded straight at a DCT
//!   scale (1/2, 1/4 or 1/8: libjpeg-turbo leaves out the finer coefficients
//!   and works at the smaller size), the largest one still twice the
//!   picture's size each way ([`denominator`]), then shrunk to fit as before
//!   ([`Picture::from_rgb`], nearest): a 1280 by 960 frame is decoded at 1/2,
//!   640 by 480, and every other pixel taken. Each of the picture's pixels is
//!   then the average of the two by two frame pixels at the one
//!   `Picture::from_jpeg` took ((4x + 2, 4y + 2) and the three after it); the
//!   mesh is cut from it as before (`mesh::crop`).
//! - **The face's own pixels** ([`Region`]) are decoded at the frame's size
//!   only where a print reads them: the rows and columns its alignment cuts,
//!   the frame first cut at its restart markers to those rows (`asd::rows`,
//!   #10241) so the rows above are never decoded, and a margin of more than
//!   an MCU kept round them. A print aligned "from the picture" reads them
//!   through the picture's own nearest mapping ([`Region::nearest`]): the
//!   pixel `Picture::from_jpeg` would have put there. So a print reads the
//!   frame's own pixels as before, value for value against a whole decode.
//! - **Anything libjpeg-turbo refuses** is decoded whole by zune-jpeg, as
//!   before ([`Pixels::Whole`]), and counted.
//!
//! Nothing is kept past the look: the region and its cut live in the look's
//! own buffers, as the whole frame did.
#![allow(unsafe_code)]

use crate::{
    asd::rows,
    faces::Face,
    picture::{Frame, MAX_SIDE, Picture, fit_scale},
};

/// The frame's pixels at its own size in `x0..x0 + width`, `y0..y0 +
/// height`: red, green and blue bytes, row by row.
pub struct Region {
    pub rgb: Vec<u8>,
    pub x0: usize,
    pub y0: usize,
    pub width: usize,
    pub height: usize,
    /// The whole frame's size.
    pub frame: (usize, usize),
    /// How much the frame is shrunk for the picture ([`fit_scale`]).
    pub scale: f32,
}

impl Region {
    /// Colour `colour` (0 red, 1 green, 2 blue) of the frame's pixel `(x,
    /// y)`, 0 to 255; 0 outside the region.
    pub fn at(&self, colour: usize, x: usize, y: usize) -> f32 {
        if x < self.x0 || y < self.y0 || x >= self.x0 + self.width || y >= self.y0 + self.height {
            return 0.0;
        }
        f32::from(self.rgb[((y - self.y0) * self.width + (x - self.x0)) * 3 + colour])
    }

    /// The picture's pixel `(x, y)` as `Picture::from_rgb` takes it from
    /// the whole frame: the frame's pixel nearest its centre.
    pub fn nearest(&self, colour: usize, x: usize, y: usize) -> f32 {
        let from_x = (((x as f32 + 0.5) / self.scale) as usize).min(self.frame.0 - 1);
        let from_y = (((y as f32 + 0.5) / self.scale) as usize).min(self.frame.1 - 1);
        self.at(colour, from_x, from_y)
    }

    /// Whether every pixel of `rect` (`x0, y0, x1, y1`, `x1` and `y1` past
    /// the last) is in the region.
    pub fn covers(&self, rect: (usize, usize, usize, usize)) -> bool {
        rect.0 >= self.x0
            && rect.1 >= self.y0
            && rect.2 <= self.x0 + self.width
            && rect.3 <= self.y0 + self.height
    }
}

/// The frame's pixels a look reads: its regions, or the whole frame where
/// libjpeg-turbo would not give one.
pub enum Pixels {
    Region(Region),
    /// zune-jpeg's whole frame and its picture, as the look decoded before.
    Whole(Picture, Frame),
}

impl Pixels {
    /// The mesh's crop of `face` (found in a picture `filled` across and
    /// down): cut from the picture's own pixels (`mesh::crop`), or from the
    /// frame at its own size with `full` (`mesh::crop_full`).
    pub fn mesh_crop(&self, filled: (usize, usize), face: &Face, full: bool) -> Option<Vec<f32>> {
        match (self, full) {
            (Self::Region(region), false) => crate::mesh::crop_region(region, filled, face),
            (Self::Region(region), true) => crate::mesh::crop_full_region(region, face),
            (Self::Whole(picture, _), false) => crate::mesh::crop(picture, face),
            (Self::Whole(_, frame), true) => crate::mesh::crop_full(frame, face),
        }
    }

    /// The face with these marks aligned for a print: from the picture's own
    /// pixels (`who::align`), or the frame at its own size with `full`
    /// (`who::align_full`).
    pub fn align(
        &self,
        filled: (usize, usize),
        marks: &[(f32, f32); 5],
        full: bool,
    ) -> Option<Vec<f32>> {
        match (self, full) {
            (Self::Region(region), false) => crate::who::align_region(region, filled, marks),
            (Self::Region(region), true) => crate::who::align_full_region(region, marks),
            (Self::Whole(picture, _), false) => crate::who::align(picture, marks),
            (Self::Whole(_, frame), true) => crate::who::align_full(frame, marks),
        }
    }

    fn covers(&self, rect: (usize, usize, usize, usize)) -> bool {
        match self {
            Self::Region(region) => region.covers(rect),
            Self::Whole(..) => true,
        }
    }
}

/// Pixels decoded around what a look reads, each way: more than an MCU
/// (16 by 16 at most).
const MARGIN: usize = 24;

/// One look's frame and the pixels decoded from it so far: each need
/// ([`LookPixels::for_rect`]) decodes, at most, the union of what was
/// decoded and what it needs.
pub struct LookPixels<'a> {
    jpeg: &'a [u8],
    /// The frame's size from its header.
    frame: Option<(usize, usize)>,
    have: Option<Pixels>,
    cut: Vec<u8>,
    /// Regions decoded, and whole frames decoded for want of one.
    pub regions: u32,
    pub wholes: u32,
}

impl<'a> LookPixels<'a> {
    pub fn new(jpeg: &'a [u8]) -> Self {
        Self {
            jpeg,
            frame: crate::camera_image::jpeg_size(jpeg)
                .map(|(width, height)| (width as usize, height as usize)),
            have: None,
            cut: Vec::new(),
            regions: 0,
            wholes: 0,
        }
    }

    /// The mesh's crop of `face`, found in a picture `filled` across and
    /// down, as `mesh::crop` (or `mesh::crop_full` with `full`) cuts it from
    /// the whole frame, from the frame's own pixels where it reads them.
    pub fn mesh_crop(
        &mut self,
        filled: (usize, usize),
        face: &Face,
        full: bool,
    ) -> Option<Vec<f32>> {
        let frame = self.frame?;
        let foot = crate::mesh::footprint(face, full.then(|| fit_scale(frame.0, frame.1)))?;
        let rect = frame_rect(foot, frame, full)?;
        self.for_rect(rect)?.mesh_crop(filled, face, full)
    }

    /// The face with these marks aligned for a print, as `who::align` (or
    /// `who::align_full` with `full`) aligns it from the whole frame, from
    /// the frame's own pixels where it reads them.
    pub fn align(
        &mut self,
        filled: (usize, usize),
        marks: &[(f32, f32); 5],
        full: bool,
    ) -> Option<Vec<f32>> {
        let frame = self.frame?;
        let foot = crate::who::align_footprint(marks, full.then(|| fit_scale(frame.0, frame.1)))?;
        let rect = frame_rect(foot, frame, full)?;
        self.for_rect(rect)?.align(filled, marks, full)
    }

    /// How many of the frame's pixels one of the picture's is, for the
    /// mesh's eye distance: with `full` the crop is cut at the frame's size.
    pub fn mesh_scale(&self, full: bool) -> f32 {
        match (full, self.frame) {
            (true, Some(frame)) => 1.0 / fit_scale(frame.0, frame.1),
            _ => 1.0,
        }
    }

    /// Pixels holding every one of `rect` (the frame's, `x1` and `y1` past
    /// the last), or none if the frame can't be decoded at all.
    pub fn for_rect(&mut self, rect: (usize, usize, usize, usize)) -> Option<&Pixels> {
        if self.have.as_ref().is_some_and(|have| have.covers(rect)) {
            return self.have.as_ref();
        }
        let want = match &self.have {
            Some(Pixels::Region(region)) => (
                rect.0.min(region.x0),
                rect.1.min(region.y0),
                rect.2.max(region.x0 + region.width),
                rect.3.max(region.y0 + region.height),
            ),
            _ => rect,
        };
        // A margin of more than an MCU each way: libjpeg-turbo's chroma
        // upsampling reads the next MCU's colour, which a region's edge
        // stands in for, so the pixels read are never at its edge.
        let frame = self.frame.unwrap_or((usize::MAX, usize::MAX));
        let want = (
            want.0.saturating_sub(MARGIN),
            want.1.saturating_sub(MARGIN),
            want.2.saturating_add(MARGIN).min(frame.0),
            want.3.saturating_add(MARGIN).min(frame.1),
        );
        let got = region(self.jpeg, want, &mut self.cut);
        // The cut holds the frame's rows: gone as soon as it is read.
        self.cut.iter_mut().for_each(|byte| *byte = 0);
        self.have = match got {
            Ok(region) => {
                self.regions += 1;
                Some(Pixels::Region(region))
            }
            Err(_) => {
                self.wholes += 1;
                Picture::from_jpeg_full(self.jpeg)
                    .ok()
                    .map(|(picture, frame)| Pixels::Whole(picture, frame))
            }
        };
        self.have.as_ref()
    }
}

/// The frame's rectangle a read of the picture's pixels `foot` (the
/// smallest and largest x and y it samples, bilinear) needs at the frame's
/// size: each sampled picture pixel's nearest frame pixel ([`Region::nearest`]),
/// or with `full`, `foot` already in the frame's pixels. Clamped to the
/// frame; `None` for a footprint not in it at all.
pub fn frame_rect(
    foot: [f32; 4],
    frame: (usize, usize),
    full: bool,
) -> Option<(usize, usize, usize, usize)> {
    if foot.iter().any(|v| !v.is_finite()) || frame.0 == 0 || frame.1 == 0 {
        return None;
    }
    let scale = fit_scale(frame.0, frame.1);
    // A sample at u reads u's floor and the pixel after it.
    let (lo_x, lo_y) = (foot[0].floor().max(0.0), foot[1].floor().max(0.0));
    let (hi_x, hi_y) = (foot[2].floor() + 1.0, foot[3].floor() + 1.0);
    let to_frame = |p: f32| if full { p } else { ((p + 0.5) / scale).floor() };
    let x0 = to_frame(lo_x).max(0.0) as usize;
    let y0 = to_frame(lo_y).max(0.0) as usize;
    let x1 = (to_frame(hi_x).max(0.0) as usize + 1).min(frame.0);
    let y1 = (to_frame(hi_y).max(0.0) as usize + 1).min(frame.1);
    (x0 < x1 && y0 < y1).then_some((x0, y0, x1, y1))
}

/// The detector's picture of one JPEG, decoded at the largest DCT scale
/// whose size is still at least the picture's each way, then shrunk to fit
/// as `Picture::from_jpeg` shrinks it; zune-jpeg's whole decode as before
/// where libjpeg-turbo refuses the frame, said by the `bool` (`true`: at a
/// scale).
pub fn picture(jpeg: &[u8]) -> Result<(Picture, bool), String> {
    picture_at(jpeg, denominator)
}

/// [`picture`] at the scale `denominator(width, height)` gives.
pub fn picture_at(
    jpeg: &[u8],
    denominator: impl FnOnce(usize, usize) -> u32,
) -> Result<(Picture, bool), String> {
    match catch(|| turbo::decode(jpeg, |width, height| (denominator(width, height), None))) {
        Ok(rgb) if rgb.height > 0 => Picture::from_rgb(&rgb.rgb, rgb.width, rgb.height)
            .map(|picture| (picture, true))
            .map_err(str::to_owned),
        _ => Picture::from_jpeg(jpeg).map(|picture| (picture, false)),
    }
}

/// The whole frame at its own size and the detector's picture shrunk from
/// it, as [`Picture::from_jpeg_full`] gives them (what a look with the gaze
/// on reads: the gaze's crop is cut from the frame at its own size), decoded
/// by libjpeg-turbo with its defaults: the accurate integer IDCT and fancy
/// upsampling, NEON on the lamp; with its picture, 28% less CPU than
/// zune-jpeg's on the lamp's small cores (22.65 against 31.61 ms, 18 Dec).
/// zune-jpeg's whole decode as before where libjpeg-turbo refuses or warns
/// on the frame, or gives fewer rows than it has, said by the `bool`
/// (`true`: libjpeg-turbo's). On the camera's frames (1280 by 960, 4:2:2)
/// the two decoders' pixels differ by rounding only: their IDCTs by at most
/// one level, their chroma upsampling and colour conversion by a few. Other
/// frames differ more: 4:2:0 by up to 7 levels, a size not a whole number
/// of MCUs by up to 39 at its edges.
pub fn whole(jpeg: &[u8]) -> Result<(Picture, Frame, bool), String> {
    let decoded = catch(|| {
        turbo::decode(jpeg, |width, height| {
            if width > MAX_SIDE || height > MAX_SIDE {
                // As zune-jpeg refuses it, before a pixel is decoded.
                std::panic::resume_unwind(Box::new("a frame too large".to_owned()));
            }
            (1, None)
        })
    });
    match decoded {
        Ok(rgb) if rgb.height > 0 && (rgb.width, rgb.height) == rgb.frame => {
            let (width, height) = rgb.frame;
            let picture = Picture::from_rgb(&rgb.rgb, width, height)?;
            let frame = Frame {
                rgb: rgb.rgb,
                width,
                height,
                scale: fit_scale(width, height),
            };
            Ok((picture, frame, true))
        }
        _ => Picture::from_jpeg_full(jpeg).map(|(picture, frame)| (picture, frame, false)),
    }
}

/// The largest of 8, 4, 2 and 1 that leaves a frame this size at least
/// twice its picture each way (`fit_scale`): 2 for 1280 by 960, 1 for 640 by
/// 480. The picture then takes every other pixel of the decode, as
/// `Picture::from_rgb` takes them, so each is the average of the two by two
/// frame pixels at the one `Picture::from_jpeg` took: a 1/4 decode (each the
/// average of four by four) moved the detector's faces more (the solo desk
/// set: 5 faces lost of 1,451, the marks 0.63 px against 0.47 px p50;
/// docs/verification/eyes-look-quarter-20261215/).
pub fn denominator(width: usize, height: usize) -> u32 {
    let scale = fit_scale(width, height);
    let (want_x, want_y) = (
        2 * (width as f32 * scale) as usize,
        2 * (height as f32 * scale) as usize,
    );
    [8u32, 4, 2]
        .into_iter()
        .find(|&d| width.div_ceil(d as usize) >= want_x && height.div_ceil(d as usize) >= want_y)
        .unwrap_or(1)
}

/// The frame's pixels at its own size in `rect` (`x0, y0, x1, y1`), the
/// frame first cut at its restart markers to the rows of `rect` where it
/// can be (`asd::rows::cut`, into `cut`), else decoded down to them.
pub fn region(
    jpeg: &[u8],
    rect: (usize, usize, usize, usize),
    cut: &mut Vec<u8>,
) -> Result<Region, &'static str> {
    let (x0, y0, x1, y1) = rect;
    let (bytes, top) = match rows::layout(jpeg) {
        Ok(layout) if y1 <= layout.height && x1 <= layout.width && layout.top(y0) > 0 => {
            match rows::cut(jpeg, &layout, y0, y1, cut) {
                Ok(top) => (&cut[..], top),
                Err(_) => (jpeg, 0),
            }
        }
        _ => (jpeg, 0),
    };
    let rgb = catch(|| {
        turbo::decode(bytes, |width, height| {
            let x1 = x1.min(width);
            let (ry0, ry1) = (y0.saturating_sub(top), y1.saturating_sub(top).min(height));
            (1, (x0 < x1 && ry0 < ry1).then_some((x0, ry0, x1, ry1)))
        })
    })
    .map_err(|_| "libjpeg did not decode the region")?;
    let frame = if top > 0 {
        rows::layout(jpeg)
            .map(|layout| (layout.width, layout.height))
            .map_err(|_| "no frame size")?
    } else {
        (rgb.frame.0, rgb.frame.1)
    };
    if rgb.height == 0 || rgb.frame.0 != frame.0 {
        return Err("libjpeg gave no rows of the region");
    }
    let region = Region {
        rgb: rgb.rgb,
        x0: rgb.origin.0,
        y0: rgb.origin.1 + top,
        width: rgb.width,
        height: rgb.height,
        frame,
        scale: fit_scale(frame.0, frame.1),
    };
    if region.covers(rect) {
        Ok(region)
    } else {
        Err("libjpeg gave less than the region")
    }
}

fn catch<T>(decode: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(decode)).map_err(|panic| {
        panic
            .downcast_ref::<String>()
            .cloned()
            .unwrap_or_else(|| "libjpeg failed".to_owned())
    })
}

// calls C: libjpeg-turbo's decompressor through mozjpeg-sys, as Light-ASD's
// grey decode does (`asd::turbo`): libjpeg's documented order (create,
// source, header, scale, start, crop and skip, read scanlines, destroy in the
// guard's drop), on buffers the call owns, its errors unwound as panics that
// `catch` catches.
mod turbo {
    use mozjpeg_sys::*;

    unsafe extern "C-unwind" fn error_exit(cinfo: &mut jpeg_common_struct) {
        let code = unsafe { (*cinfo.err).msg_code };
        std::panic::resume_unwind(Box::new(format!("libjpeg error {code}")));
    }

    /// Warnings (a corrupt frame's) are counted by libjpeg, never printed.
    unsafe extern "C-unwind" fn output_message(_cinfo: &mut jpeg_common_struct) {}

    struct Guard(jpeg_decompress_struct);

    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe { jpeg_destroy_decompress(&mut self.0) };
        }
    }

    /// Red, green and blue bytes of `width` by `height` from `origin` of a
    /// decode `frame` in size (at its scale).
    pub struct Rgb {
        pub rgb: Vec<u8>,
        pub width: usize,
        pub height: usize,
        pub origin: (usize, usize),
        pub frame: (usize, usize),
    }

    /// RGB of `jpeg`: `plan(width, height)` (the frame's size) says the
    /// scale's denominator (1, 2, 4 or 8) and the region of the scaled
    /// frame to give (`x0, y0, x1, y1`), or all of it.
    pub fn decode(
        jpeg: &[u8],
        plan: impl FnOnce(usize, usize) -> (u32, Option<(usize, usize, usize, usize)>),
    ) -> Rgb {
        // The error manager outlives the decompressor, which points at it.
        let mut err: Box<jpeg_error_mgr> = Box::new(unsafe { std::mem::zeroed() });
        unsafe { jpeg_std_error(&mut err) };
        err.error_exit = Some(error_exit);
        err.output_message = Some(output_message);
        let mut guard = Guard(unsafe { std::mem::zeroed() });
        let cinfo = &mut guard.0;
        cinfo.common.err = &mut *err;
        unsafe {
            jpeg_create_decompress(cinfo);
            jpeg_mem_src(cinfo, jpeg.as_ptr(), jpeg.len() as _);
            jpeg_read_header(cinfo, 1);
        }
        let (denominator, want) = plan(cinfo.image_width as usize, cinfo.image_height as usize);
        cinfo.out_color_space = J_COLOR_SPACE::JCS_RGB;
        cinfo.scale_num = 1;
        cinfo.scale_denom = denominator;
        unsafe { jpeg_start_decompress(cinfo) };
        let frame = (cinfo.output_width as usize, cinfo.output_height as usize);
        let (x0, y0, x1, y1) = want.unwrap_or((0, 0, frame.0, frame.1));
        let (x1, y1) = (x1.min(frame.0), y1.min(frame.1));
        let (mut xoff, mut width) = (x0 as JDIMENSION, x1.saturating_sub(x0) as JDIMENSION);
        if x0 > 0 || x1 < frame.0 {
            // Moves the left edge back to the iMCU boundary and widens.
            unsafe { jpeg_crop_scanline(cinfo, &mut xoff, &mut width) };
        }
        if y0 > 0 {
            unsafe { jpeg_skip_scanlines(cinfo, y0 as JDIMENSION) };
        }
        let stride = cinfo.output_width as usize * 3;
        let rows = y1.saturating_sub(y0);
        let mut rgb = vec![0u8; stride * rows];
        let mut read = 0;
        while read < rows && (cinfo.output_scanline as usize) < frame.1 {
            let mut row = rgb[read * stride..].as_mut_ptr();
            let got = unsafe { jpeg_read_scanlines(cinfo, &mut row, 1) } as usize;
            if got == 0 {
                break;
            }
            read += got;
        }
        // A frame libjpeg had to patch (a scan cut short, a bad marker: it
        // warns and fills grey) is refused, so it is read as before.
        if unsafe { (*cinfo.common.err).num_warnings } > 0 {
            std::panic::resume_unwind(Box::new("libjpeg warned".to_owned()));
        }
        if (cinfo.output_scanline as usize) < frame.1 {
            // The rows below are not wanted.
            unsafe { jpeg_abort_decompress(cinfo) };
        }
        rgb.truncate(read * stride);
        Rgb {
            rgb,
            width: stride / 3,
            height: read,
            origin: (xoff as usize, y0),
            frame,
        }
    }
}

#[cfg(test)]
mod tests;
