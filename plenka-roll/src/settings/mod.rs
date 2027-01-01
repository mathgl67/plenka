// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Command-line argument types shared by several commands.

mod parse;

pub use parse::*;
use std::path::PathBuf;

/// A rectangle in mm: left, top, width, height (a scan's `--area`, a
/// frame's place in the holder, a picture in its scan).
pub type AreaMm = (f64, f64, f64, f64);

/// Which scanner, for the commands that talk to one.
#[derive(clap::Args, Clone)]
pub struct DeviceArgs {
    /// Device to use, as VID:PID in hex, or VID:PID@PORT for one of two of
    /// the same model, as `plenka list` shows them (default: first known scanner)
    #[arg(long, short)]
    pub device: Option<String>,
}

impl DeviceArgs {
    pub fn get(&self) -> Option<&str> {
        self.device.as_deref()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum SourceArg {
    /// Reflective documents and prints on the glass
    Flatbed,
    /// Film in the holders (transparency unit, area 1; V850: focus at 2.5 mm)
    Holder,
    /// Film laid on the glass (transparency unit, area 2; V850: focus at 0.0 mm)
    Glass,
}

/// Where `scan-frames` finds the film.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, clap::ValueEnum)]
pub enum FilmSourceArg {
    /// In the film holders (transparency unit, area 1; V850: focus at 2.5 mm)
    #[default]
    Holder,
    /// Laid on the glass, e.g. 8x10 sheets (transparency unit, area 2;
    /// V850: focus at 0.0 mm); no infrared pass there
    Glass,
}

impl FilmSourceArg {
    /// As `plenka scan --source` takes it.
    pub fn source(self) -> SourceArg {
        match self {
            FilmSourceArg::Holder => SourceArg::Holder,
            FilmSourceArg::Glass => SourceArg::Glass,
        }
    }
}

/// Transfer curve of a scan.
#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum GammaArg {
    /// Linear: what conversion needs
    #[value(name = "1.0", alias = "1")]
    Linear,
    /// Gamma 1.8, for viewing the scan as it is
    #[value(name = "1.8")]
    G18,
}

impl GammaArg {
    /// The ESC/I gamma code.
    pub fn code(self) -> u8 {
        match self {
            GammaArg::Linear => plenka_drivers::esci::job::gamma::LINEAR,
            GammaArg::G18 => plenka_drivers::esci::job::gamma::G18,
        }
    }
}

/// What `plenka dev scan` tries of the ESC/I protocol; the defaults are
/// what every other scan sends.
#[derive(clap::Args, Clone, Copy, Debug, Default)]
pub struct Experiments {
    /// FS W scanning mode byte (VueScan uses 1)
    #[arg(long, default_value_t = 0, help_heading = "Experimental")]
    pub scan_mode: u8,
    /// Gain of the linear gamma tables sent before every scan (default 1; VueScan: 3.6)
    #[arg(long, help_heading = "Experimental")]
    pub table_gain: Option<f64>,
    /// ESC e option of the visible pass with --ice: 4 (default, as Epson
    /// Scan 2) or 1 (as VueScan)
    #[arg(long, value_name = "1|4", requires = "ice", value_parser = parse_ice_rgb_option, help_heading = "Experimental")]
    pub ice_rgb_option: Option<u8>,
    /// The infrared pass of --ice as Epson's "ICE Lite" (option 6)
    #[arg(long, requires = "ice", help_heading = "Experimental")]
    pub ice_lite: bool,
    /// Lines per block, 1 or an even number (default: what fits in 256 KiB;
    /// VueScan: 2)
    #[arg(long, value_name = "N", help_heading = "Experimental")]
    pub block_lines: Option<u8>,
}

fn parse_ice_rgb_option(s: &str) -> Result<u8, String> {
    match s {
        "1" => Ok(1),
        "4" => Ok(4),
        _ => Err("1 or 4".into()),
    }
}

/// `plenka scan` (and `plenka dev scan`).
#[derive(clap::Args, Clone)]
pub struct ScanArgs {
    #[command(flatten)]
    pub device: DeviceArgs,
    /// Output file, a TIFF
    #[arg(short, long, default_value = "scan.tiff", value_parser = parse_tiff_path)]
    pub output: PathBuf,
    /// Resolution in dpi
    #[arg(short, long, default_value_t = 150)]
    pub resolution: u32,
    /// Light source and film position
    #[arg(long, value_enum, default_value_t = SourceArg::Flatbed)]
    pub source: SourceArg,
    /// Color mode
    #[arg(long, value_enum, default_value_t = ModeArg::Color)]
    pub mode: ModeArg,
    /// Bits per channel
    #[arg(long, default_value_t = 8, value_parser = parse_depth)]
    pub depth: u8,
    /// Area in millimetres: left,top,width,height (default: whole source)
    #[arg(long, value_parser = parse_area)]
    pub area: Option<AreaMm>,
    /// Transfer curve (default: 1.0 for film, 1.8 for the flatbed)
    #[arg(long, value_enum)]
    pub gamma: Option<GammaArg>,
    /// Film type (default: raw transmission, right for slides and B&W)
    #[arg(long, value_enum)]
    pub film: Option<FilmArg>,
    /// Focus position in mm (-2 to 6; default: leave as is)
    #[arg(long, allow_hyphen_values = true, value_parser = parse_focus)]
    pub focus: Option<f64>,
    /// Digital ICE: also scan the infrared channel to <output>-ir.tiff (film sources)
    #[arg(long)]
    pub ice: bool,
    /// Bits of the infrared pass with --ice: 8 (Epson Scan) or 16 (VueScan)
    #[arg(long, default_value_t = 8, value_parser = parse_depth)]
    pub ir_depth: u8,
    /// Readings averaged per output line: the scan runs at N times the
    /// vertical resolution (VueScan's "Number of samples"); N times slower
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=4))]
    pub samples: u32,
    /// How the TIFF is stored: lossless (Deflate: smaller, the pixels kept
    /// exactly) or none (uncompressed)
    #[arg(long, value_enum, default_value_t = Compression::Lossless)]
    pub compression: Compression,
}

impl ScanArgs {
    /// The `plenka scan` command line with these settings, quoted for a
    /// shell. Options at their default are left out.
    pub fn command_line(&self) -> String {
        fn name(v: impl clap::ValueEnum) -> String {
            v.to_possible_value().map(|p| p.get_name().to_string()).unwrap_or_default()
        }
        let mut c = vec!["plenka".to_string(), "scan".into()];
        let mut opt = |k: &str, v: String| c.extend([k.to_string(), shell_quote(&v)]);
        if let Some(d) = &self.device.device {
            opt("-d", d.clone());
        }
        opt("--source", name(self.source));
        if let Some(f) = self.film {
            opt("--film", name(f));
        }
        opt("-r", self.resolution.to_string());
        if self.mode != ModeArg::Color {
            opt("--mode", name(self.mode));
        }
        opt("--depth", self.depth.to_string());
        if let Some(g) = self.gamma {
            opt("--gamma", name(g));
        }
        if let Some(f) = self.focus {
            opt("--focus", f.to_string());
        }
        if self.samples != 1 {
            opt("--samples", self.samples.to_string());
        }
        if self.ice && self.ir_depth != 8 {
            opt("--ir-depth", self.ir_depth.to_string());
        }
        if self.compression != Compression::Lossless {
            opt("--compression", name(self.compression));
        }
        if let Some((l, t, w, h)) = self.area {
            opt("--area", format!("{l:.1},{t:.1},{w:.1},{h:.1}"));
        }
        opt("-o", self.output.display().to_string());
        if self.ice {
            c.push("--ice".into());
        }
        c.join(" ")
    }
}

/// `plenka scan-frames`.
#[derive(clap::Args, Clone)]
pub struct ScanFramesArgs {
    #[command(flatten)]
    pub device: DeviceArgs,
    /// The roll's folder (ending with /), or a prefix for its files
    ///
    /// Output prefix: files are <prefix>-01.tiff, <prefix>-02.tiff, ...
    /// A directory (an existing one, or ending with /, created if needed)
    /// holds the roll: dir/01.tiff, dir/02.tiff, ... (a roll begun with
    /// a prefix there goes on with it)
    #[arg(short, long, default_value = "frame")]
    pub output: String,
    /// Only preview and detect, do not scan the frames
    #[arg(long)]
    pub dry_run: bool,
    /// Also convert the frames to positives
    ///
    /// Also convert the frames to positives (into the folders of the roll's
    /// export recipes, named by --name), as one roll: with the frames of
    /// earlier batches of the same prefix
    #[arg(long)]
    pub convert: bool,
    /// Number of the first frame of this batch (next: after those scanned)
    ///
    /// Number of the first frame of this batch. By default the roll goes
    /// on after the frames already scanned under the prefix (a roll in
    /// several holder loads); a number is rarely needed. Scans are never
    /// overwritten
    #[arg(long, default_value = "next", value_parser = parse_first)]
    pub first: FirstArg,
    /// Where the film lies: in the holders, or on the glass (8x10 and
    /// other sheets; focus on the glass, no infrared pass)
    #[arg(long, value_enum, default_value_t = FilmSourceArg::Holder, help_heading = "Scan")]
    pub source: FilmSourceArg,
    /// Resolution of the frame scans in dpi
    #[arg(short, long, default_value_t = 2400, help_heading = "Scan")]
    pub resolution: u32,
    /// Resolution of the holder's preview in dpi, a multiple of 100 up to
    /// 800: finer to see the frames when placing them by hand. Frames are
    /// found on it reduced to 100 dpi
    #[arg(long, value_name = "DPI", default_value_t = 100, value_parser = parse_preview_resolution, help_heading = "Scan")]
    pub preview_resolution: u32,
    /// Scan these pictures of the holder without a preview: 1-6, or 1+2,3-5
    ///
    /// Scan these pictures of the holder (1-6, or 1,3-5) without a preview:
    /// for a scanner whose holder has them at known places (FS4000US). Each
    /// is scanned whole; the conversion crops it. 1+2, 3+4 and 5+6: a
    /// panoramic picture over the two
    #[arg(long, value_name = "PICTURES", value_parser = crate::scanning::parse_pictures, help_heading = "Scan")]
    pub pictures: Option<crate::scanning::Chosen>,
    /// Color mode
    #[arg(long, value_enum, default_value_t = ModeArg::Color, help_heading = "Scan")]
    pub mode: ModeArg,
    /// Bits per channel
    #[arg(long, default_value_t = 16, value_parser = parse_depth, help_heading = "Scan")]
    pub depth: u8,
    /// Transfer curve of the frame scans (--convert needs 1.0)
    #[arg(long, value_enum, default_value = "1.0", help_heading = "Scan")]
    pub gamma: GammaArg,
    /// Digital ICE: infrared pass for each frame (<prefix>-NN-ir.tiff), used by
    /// --convert to remove dust and scratches. Color film only.
    #[arg(long, help_heading = "Scan")]
    pub ice: bool,
    /// Bits of the infrared pass with --ice: 8 (Epson Scan) or 16 (VueScan)
    #[arg(long, default_value_t = 8, value_parser = parse_depth, help_heading = "Scan")]
    pub ir_depth: u8,
    /// Readings averaged per output line: the scan runs at N times the
    /// vertical resolution (VueScan's "Number of samples"); N times slower
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=4), help_heading = "Scan")]
    pub samples: u32,
    #[command(flatten)]
    pub detect: DetectArgs,
    /// A preset's settings, under the options given (with --convert)
    ///
    /// The settings of a preset (`plenka presets` lists them), over the
    /// roll's and under the options given here; repeat for several, the last
    /// one's settings first (with --convert)
    #[arg(long, value_name = "NAME")]
    pub preset: Vec<String>,
    /// Conversion settings (with --convert)
    #[command(flatten)]
    pub convert_args: ConvertArgs,
}

#[derive(clap::Args, Clone)]
pub struct ConvertArgs {
    /// Film base transmission (0..1): one value for gray scans, r,g,b for
    /// color; default: estimated on the frames (median over a roll)
    #[arg(long, hide_short_help = true, value_parser = parse_base, help_heading = "Tone")]
    pub base: Option<BaseArg>,
    /// Film contrast: about 0.55-0.7 for normal development (lower = more contrast)
    #[arg(long, hide_short_help = true, default_value_t = 0.6, value_parser = positive_f32, help_heading = "Tone")]
    pub film_gamma: f32,
    /// Percent of pixels clipped to black (with --black-point auto)
    #[arg(long, hide_short_help = true, default_value_t = 0.1, value_parser = clip_percent, help_heading = "Tone")]
    pub black_clip: f64,
    /// Percent of pixels clipped to white (with --white-point auto)
    #[arg(long, hide_short_help = true, default_value_t = 0.1, value_parser = clip_percent, help_heading = "Tone")]
    pub white_clip: f64,
    /// Negatives: the density above the film base rendered black, one value
    /// (B&W) or r,g,b (color: the shadows made neutral); auto: measured on
    /// the frames (--black-clip). Not the scanner's black level (--black)
    #[arg(long, hide_short_help = true, default_value = "auto", value_parser = parse_point, help_heading = "Tone")]
    pub black_point: PointArg,
    /// Negatives: the density above the film base rendered white, one value
    /// (B&W) or r,g,b (color: the highlights made neutral); auto: measured
    /// on the frames (--white-clip). Set, it is white: the automatic
    /// exposure is 0
    #[arg(long, hide_short_help = true, default_value = "auto", value_parser = parse_point, help_heading = "Tone")]
    pub white_point: PointArg,
    /// Exposure of the positive: auto, or stops
    ///
    /// Exposure of the positive: auto (log-average at 18% grey, less if the
    /// brightest 5% would lose detail) or stops, where 0 puts white on the
    /// brightest highlight
    #[arg(long, default_value = "auto", value_parser = parse_exposure, allow_hyphen_values = true, help_heading = "Tone")]
    pub exposure: ExposureArg,
    /// Highlight shoulder knee (0..1): highlights above it roll off to white
    /// instead of clipping; 1 disables it
    #[arg(long, hide_short_help = true, default_value_t = 0.6, value_parser = fraction_f32, help_heading = "Tone")]
    pub shoulder: f32,
    /// Color: 0..1, how much the shoulder keeps the hue of bright colors
    /// (rolled off channel by channel, an orange sunset goes yellow and a
    /// blue sky cyan); 0: channel by channel
    #[arg(long, hide_short_help = true, default_value_t = 0.0, value_parser = fraction_f32, help_heading = "Tone")]
    pub preserve_hue: f32,
    /// Color: 0..1, how much the per-channel contrast is set to make the
    /// near-gray midtones neutral instead of following the film's density
    /// ranges (removes a cast in the midtones, e.g. on Portra); 0 disables
    #[arg(long, hide_short_help = true, default_value_t = 1.0, value_parser = fraction_f32, help_heading = "Color")]
    pub neutral_mids: f32,
    /// Color: 0..1, restore the colors of faded film (old slides and
    /// negatives): each layer's densities matched to the least faded one's
    /// over the roll's near-gray pixels (each slide's half its own), a
    /// faded negative's contrast brought back up, the colors made livelier
    /// as much as the film faded; 0 disables
    #[arg(long, hide_short_help = true, default_value_t = 0.0, value_parser = fraction_f32, help_heading = "Color")]
    pub restore: f32,
    /// Slides: 0..1, how much of the scanner's own colors is corrected (its
    /// red, green and blue are not the screen's: uncorrected, blues and
    /// greens are dull); 1 by default on slides. Grays stay. For scans of
    /// the V700, V750, V800 and V850, as the file says; 0 disables
    #[arg(long, hide_short_help = true, default_value_t = 0.0, value_parser = fraction_f32, help_heading = "Color")]
    pub slide_color: f32,
    /// Color correction, stops for r,g,b
    ///
    /// Color correction in stops per channel, r,g,b, on top of the automatic
    /// balance (e.g. 0,-0.2,0 removes green; +0.1,0,-0.1 warms)
    #[arg(long, value_parser = parse_rgb, allow_hyphen_values = true, help_heading = "Color")]
    pub balance: Option<[f32; 3]>,
    /// Color correction of the shadows alone, stops for r,g,b
    ///
    /// Color correction of the shadows alone, in stops per channel, r,g,b
    /// (-1 to 1), on top of --balance: whole 3 stops under middle gray,
    /// nothing at middle gray (e.g. 0,-0.2,0: green shadows made neutral,
    /// the highlights left)
    #[arg(long, hide_short_help = true, value_parser = parse_tint, allow_hyphen_values = true, help_heading = "Color")]
    pub balance_shadows: Option<[f32; 3]>,
    /// Color correction of the highlights alone, stops for r,g,b
    ///
    /// Color correction of the highlights alone, as --balance-shadows:
    /// whole at white, nothing at middle gray
    #[arg(long, hide_short_help = true, value_parser = parse_tint, allow_hyphen_values = true, help_heading = "Color")]
    pub balance_highlights: Option<[f32; 3]>,
    /// Mirror the positive left-right
    ///
    /// Mirror the positive left-right before rotating (film scanned emulsion
    /// side up: text reads backwards)
    #[arg(long, help_heading = "Geometry")]
    pub mirror: bool,
    /// Crop to the picture, or keep the whole scan
    ///
    /// Crop to the picture: auto trims the clear film and the holder
    /// around it (2.5 mm a side, further where the picture's edge is seen), before the analysis; none keeps
    /// the whole scan
    #[arg(long, value_enum, default_value_t = CropArg::Auto, help_heading = "Geometry")]
    pub crop: CropArg,
    /// The picture set by hand, instead of --crop: left,top,width,height in
    /// mm in the straightened scan (a frame's setting; the interface's
    /// Negative view draws it)
    #[arg(long, hide_short_help = true, value_name = "L,T,W,H", value_parser = parse_area, help_heading = "Geometry")]
    pub picture: Option<AreaMm>,
    /// The picture's proportions: a film format, W:H, or free
    ///
    /// The picture's proportions, long side to short: a film format (135,
    /// 645, 6x6, 6x7, 6x9, 4x5…), W:H (3:2, 7:5, 2.35:1) or a number;
    /// turned as the picture is; the picture, found or set by hand, is cut
    /// to it about its center; free keeps it as it is
    #[arg(long, default_value = "free", value_parser = parse_ratio, help_heading = "Geometry")]
    pub ratio: Ratio,
    /// Turn the picture by a few degrees, -45 to 45, clockwise positive as
    /// the positive is seen (a horizon made level): the picture, found or
    /// set by hand, is cut from the scan turned so, shrunk about its center
    /// until no corner shows what is outside it (set by hand: the scan)
    #[arg(long, hide_short_help = true, default_value_t = 0.0, value_name = "DEGREES", value_parser = parse_angle, allow_hyphen_values = true, help_heading = "Geometry")]
    pub angle: f64,
    /// Put converging lines right: V,H[,F], in degrees
    ///
    /// Put converging lines right, as if the camera had been held level: V,
    /// degrees it pointed up (a building's sides that meet above; negative:
    /// down), H, degrees it pointed right, each -45 to 45, and F, its focal
    /// length, 12 to 400 mm for a picture 36 mm long (27 without it: it
    /// changes the proportions). Up and right on the scan, before --rotate
    /// and --mirror; about the scan's center, before --angle. The picture is
    /// shrunk as with --angle. auto finds it, and the turn that goes with
    /// it, by the picture's straight lines (added to --angle; nothing is
    /// changed when they are too few or do not agree). none leaves it
    #[arg(long, default_value = "none", value_name = "V,H[,F]|auto", value_parser = parse_perspective, allow_hyphen_values = true, help_heading = "Geometry")]
    pub perspective: Perspective,
    /// Stretch the picture, after --perspective and --angle: percent added
    /// to its height on the scan over its width, -50 to 100 (a strong
    /// correction may leave it too tall or too wide)
    #[arg(long, hide_short_help = true, default_value_t = 0.0, value_name = "PERCENT", value_parser = parse_stretch, allow_hyphen_values = true, help_heading = "Geometry")]
    pub stretch: f64,
    /// Straighten a frame scanned askew: auto measures the picture's edges
    /// and turns the frame back (up to 3 degrees), before the crop; none
    /// leaves it
    #[arg(long, hide_short_help = true, value_enum, default_value_t = CropArg::Auto, help_heading = "Geometry")]
    pub deskew: CropArg,
    /// The film's frame format (`convert --frame-size`, scan-frames', or
    /// `frame-size` in plenka.toml): the picture size for the crop when the
    /// roll cannot measure it.
    #[arg(skip)]
    pub frame_size: Option<plenka_filmscan::frames::FrameSize>,
    /// Negatives or slides (`convert --film`, scan-frames', or `film` in
    /// plenka.toml).
    #[arg(skip)]
    pub film: RollFilm,
    /// The frame is rejected (`reject` in plenka.toml): never written, though
    /// it still counts in the roll's analysis.
    #[arg(skip)]
    pub reject: bool,
    /// The frame is left out of the roll's analysis (`uncounted` in
    /// plenka.toml): blank, fogged. It is rendered on it all the same.
    #[arg(skip)]
    pub uncounted: bool,
    /// The `exposure` of a frame's settings is the one given for the roll: the
    /// frame has it with its own part (`--frame-exposure`).
    #[arg(skip)]
    pub exposure_of_roll: bool,
    /// The analysis the frame was set on (`reference` in plenka.toml), kept
    /// while the roll's moves.
    #[arg(skip)]
    pub reference: Option<std::sync::Arc<crate::convert::Reference>>,
    /// Soften the grain, 0 to 1
    ///
    /// 0..1: soften the luminance grain (edge-preserving, set from the
    /// grain measured on each frame at each level; grain is softened, not
    /// removed)
    #[arg(long, default_value_t = 0.0, value_parser = fraction_f32, help_heading = "Sharpness")]
    pub grain: f32,
    /// 0..1: remove the color speckle of color film grain (the color is
    /// smoothed along the picture's edges; luminance untouched)
    #[arg(long, hide_short_help = true, default_value_t = 1.0, value_parser = fraction_f32, help_heading = "Sharpness")]
    pub color_noise: f32,
    /// Capture sharpening: the scanner's blur, a Gaussian of this standard
    /// deviation on the film in µm, undone by deconvolution on the linear
    /// scan (Richardson-Lucy, halo-free); 0: off. Try 5 to 10 µm. Before
    /// --sharpen, which only steepens edges on the positive
    #[arg(long, hide_short_help = true, default_value_t = 0.0, value_parser = blur_um, help_heading = "Sharpness")]
    pub deblur: f32,
    /// Sharpening, 0 (off) to 1 and more
    ///
    /// Sharpening: unsharp mask on the luminance, amount of detail added
    /// (0 off, 0.5 moderate, 1 the detail doubled). Not on DNG
    #[arg(long, default_value_t = 0.5, value_parser = non_negative_f32, help_heading = "Sharpness")]
    pub sharpen: f32,
    /// Sharpening radius on the film, in µm (the same look at any
    /// resolution; the V850 resolves about 10 µm)
    #[arg(long, hide_short_help = true, default_value_t = 10.0, value_parser = radius_um, help_heading = "Sharpness")]
    pub sharpen_radius: f32,
    /// Detail fainter than this (0..1 of the output range) is not
    /// sharpened, which spares fine grain and noise
    #[arg(long, hide_short_help = true, default_value_t = 0.01, value_parser = non_negative_f32, help_heading = "Sharpness")]
    pub sharpen_threshold: f32,
    /// Contrast, -1.5 to 4
    ///
    /// -1.5..4: contrast around middle grey (the tones' slope times 1 +
    /// contrast/2), on the luminance so hues stay; past 1, as hard as the
    /// hardest papers. 0: as analysed
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true, value_parser = contrast, help_heading = "Tone")]
    pub contrast: f32,
    /// Point curve: x:y,… points, or a classic one (strong-contrast, matte…)
    ///
    /// Point curve on the positive's gray levels (0..1 as displayed), on
    /// the luminance so hues stay: x:y points, e.g. 0.25:0.2,0.75:0.8 for
    /// more contrast; the ends 0:0 and 1:1 unless given (0:0.05 lifts the
    /// blacks); or a classic one: linear, low-contrast, medium-contrast,
    /// strong-contrast, matte, brighter, darker, open-shadows. none: no
    /// curve. Not on DNG
    #[arg(long, value_name = "X:Y,…", value_parser = parse_curve, help_heading = "Tone")]
    pub curve: Option<plenka_filmscan::curve::Curve>,
    /// Color saturation, -1 to 1
    ///
    /// -1..1: color saturation, the colors' chroma scaled at constant hue
    /// and luminance (-1: gray, 1: twice the chroma). Color scans only
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true, value_parser = unit_range_f32, help_heading = "Color")]
    pub saturation: f32,
    /// -1..1: vibrance, saturation of the muted colors only (skin, foliage
    /// gain; vivid colors are left as they are). Color scans only
    #[arg(long, hide_short_help = true, default_value_t = 0.0, allow_hyphen_values = true, value_parser = unit_range_f32, help_heading = "Color")]
    pub vibrance: f32,
    /// Local tone (dodge and burn), 0 to 1
    ///
    /// 0..1: local tone, as a printer dodges and burns: large bright and
    /// dark areas move towards middle grey (at 1, half their distance, at
    /// most 2 stops), the detail stays. For white interiors, backlit
    /// windows. 0: off; 1 looks flat
    #[arg(long, default_value_t = 0.5, value_parser = fraction_f32, help_heading = "Tone")]
    pub local: f32,
    /// Light areas darker or lighter, -1 to 1
    ///
    /// -1..1: the light areas alone darker (below 0: a sky nearly white gets
    /// its clouds back) or lighter, by up to 1.25 stops; the rest of the
    /// picture and the colors stay. 0: off. Not on DNG
    #[arg(long, hide_short_help = true, default_value_t = 0.0, allow_hyphen_values = true, value_parser = unit_range_f32, help_heading = "Tone")]
    pub highlights: f32,
    /// Dark areas lighter or darker, -1 to 1
    ///
    /// -1..1: the dark areas alone lighter (above 0: what lies in the dark
    /// shows) or darker, by up to 2 stops; the rest of the picture and the
    /// colors stay. 0: off. Not on DNG
    #[arg(long, hide_short_help = true, default_value_t = 0.0, allow_hyphen_values = true, value_parser = unit_range_f32, help_heading = "Tone")]
    pub shadows: f32,
    /// 0..1: clarity, local contrast: texture of a few hundredths of the
    /// picture (a face's modelling, bark, clouds) stands out, edges get no
    /// halo, grain is left alone (at 1, that texture's contrast doubled, at
    /// most 1 stop). 0: off
    #[arg(long, hide_short_help = true, default_value_t = 0.0, value_parser = fraction_f32, help_heading = "Tone")]
    pub clarity: f32,
    /// Black and white: none, selenium, sepia, gold, selenium-gold, or tints of your own
    ///
    /// Black and white positives colored as a print is in a toner's bath, their
    /// tones unmoved: none, selenium (cold shadows), sepia (warm), gold (cool
    /// highlights), selenium-gold (one bath after the other), or
    /// HUE:STRENGTH,HUE:STRENGTH, the shadows' tint then the
    /// highlights', as 250:10,70:30 (degrees: 30 red, 70 brown, 110 yellow,
    /// 145 green, 260 blue, 330 purple; strength 0 to 100). The files are
    /// then in color. Not on DNG
    #[arg(long, hide_short_help = true, value_name = "TONER", default_value = "none", value_parser = parse_toning, help_heading = "Tone")]
    pub toning: plenka_filmscan::toning::Toning,
    /// -3..3: vignette, the exposure added in the picture's corners, in
    /// stops: negative burns them in, as under the enlarger, positive lights
    /// them up. It follows the crop, before the highlights' shoulder. 0:
    /// off. Not on DNG
    #[arg(long, hide_short_help = true, value_name = "STOPS", default_value_t = 0.0, allow_hyphen_values = true, value_parser = vignette_stops, help_heading = "Tone")]
    pub vignette: f32,
    /// 0..1: how much of the picture the vignette leaves alone, from the
    /// center (0) to the corners (1); the smaller, the wider and softer the
    /// fall-off
    #[arg(long, hide_short_help = true, default_value_t = 0.2, value_parser = fraction_f32, help_heading = "Tone")]
    pub vignette_size: f32,
    /// A mask: a part of the picture lighter, darker, livelier; repeat for
    /// several
    ///
    /// A mask, a part of the picture made lighter or darker (dodge and
    /// burn): SHAPE;SETTING=VALUE;… The shape, in mm of the scan:
    /// gradient:x0,y0,x1,y1 (whole at the first place, nothing at the
    /// second), circle:x,y,rx,ry[,angle] or brush. The settings: exposure
    /// (stops, -3 to 3), contrast, clarity, saturation (-1 to 1), balance
    /// (r,g,b in stops), grain and sharpen (-1 to 1, added to --grain and
    /// --sharpen), amount (0 to 1), feather (a circle's edge, 0 to 1),
    /// invert, follow (stop at the picture's edges), tones (FROM,TO[,SOFT],
    /// 0 black to 1 white: act on those only), off, and brush strokes: paint= or erase=
    /// SIZE,FEATHER,OPACITY:x,y x,y … Best set for one frame, in
    /// plenka.toml. Not on DNG
    #[arg(long, hide_short_help = true, value_name = "MASK", value_parser = parse_zone, help_heading = "Tone")]
    pub zone: Vec<plenka_filmscan::zone::Zone>,
    /// 0..1: how far each frame's automatic exposure goes from the roll's (0:
    /// a dark frame stays dark) to its own (1: every frame as light). An
    /// exposure given for the roll moves all its frames by as much. Not with a
    /// white point set by hand, nor --per-frame
    #[arg(long, default_value_t = FRAME_EXPOSURE, value_parser = fraction_f32, help_heading = "Tone")]
    pub frame_exposure: f32,
    /// 0..1: how far each frame of a roll departs from the roll's analysis
    /// towards its own black and white points (at most 0.15 density, and a
    /// small part of its color cast); the film base, contrasts and exposure
    /// (--frame-exposure) stay the roll's. 0: one setting for the roll
    #[arg(long, hide_short_help = true, default_value_t = 0.0, value_parser = fraction_f32, help_heading = "Tone")]
    pub adapt: f32,
    /// Analyse and render each frame on its own instead of the whole roll
    /// with one film base, color balance and exposure
    #[arg(long, hide_short_help = true, help_heading = "Output")]
    pub per_frame: bool,
    /// Rotate the positive: auto, or 0, 90, 180, 270 degrees clockwise
    ///
    /// Rotate the positive clockwise by 0, 90, 180 or 270 degrees, or auto:
    /// the way the camera is held, upright by a roll vote (the light comes
    /// from above), a frame shot with the camera turned turned on its own;
    /// 0 keeps the frames as scanned.
    /// A list (auto,auto,90) gives one per frame; the last one repeats.
    /// N=angle sets frame N of the roll (its number in the file name):
    /// auto,10=270 corrects one frame
    #[arg(long, default_value = "auto", value_delimiter = ',', value_parser = parse_rotate_entry, help_heading = "Geometry")]
    pub rotate: Vec<RotateEntry>,
    /// Color space of color positives: srgb, adobe-rgb or prophoto (wider:
    /// saturated colors sRGB clips are kept; for 16-bit TIFF and editing,
    /// with the ICC profile embedded). Not for DNG
    #[arg(long, hide_short_help = true, value_enum, default_value_t = ColorSpaceArg::Srgb, help_heading = "Output")]
    pub color_space: ColorSpaceArg,
    /// Bits per sample of a TIFF positive
    #[arg(long, hide_short_help = true, default_value_t = 16, value_parser = parse_depth, help_heading = "Output")]
    pub output_depth: u8,
    /// How TIFF and DNG files are stored: lossless (TIFF: Deflate, DNG:
    /// lossless JPEG; smaller, the pixels kept exactly) or none
    /// (uncompressed). With scan-frames, the raw scans too
    #[arg(long, hide_short_help = true, value_enum, default_value_t = Compression::Lossless, help_heading = "Output")]
    pub compression: Compression,
    /// Positive file format, with -o
    ///
    /// Positive file format; by default taken from the -o file name, else
    /// TIFF. dng: linear DNG before the tone curve (exposure as
    /// BaselineExposure, 1 stop of headroom), for raw converters
    #[arg(long, value_enum, help_heading = "Output")]
    pub format: Option<OutFormat>,
    /// Reduce the positive to this long edge in pixels, with -o
    ///
    /// Reduce the positive to this long edge, in pixels, instead of the
    /// scan's full size (never enlarged; not for DNG)
    #[arg(long, value_name = "PX", help_heading = "Output")]
    pub resize: Option<u32>,
    /// Also write a reduced copy next to each positive, FORMAT:PX (jpeg or
    /// tiff, long edge in pixels; e.g. jpeg:2048 for the web), named
    /// <positive>-<PX>.<ext>; repeat for several
    #[arg(long, hide_short_help = true, value_name = "FORMAT:PX", value_parser = parse_extra, help_heading = "Output")]
    pub extra: Vec<Extra>,
    /// Put a border around the positives: one of `plenka borders`, 5 (% of
    /// the short edge), width=5,color=black,line=0.3…, or none
    ///
    /// Put a border around the positives, written by -o or by the
    /// recipes (see --border-on): a name of the user's borders.toml, a width alone, or
    /// fields: width, bottom (added below), line (a thin line's thickness)
    /// and gap (between the picture and the line), in % of the picture's
    /// short edge; rough: how uneven the line's outer edge is, 0 to 100, as
    /// that of a filed negative carrier; color and line-color: white, black,
    /// gray, off-white or #rrggbb; ratio: the file's W:H, reached by adding
    /// border, turned as the picture is unless turn=false (a recipe's ratio
    /// comes first). --resize is then the size with the border. Never on
    /// DNG; none: no border
    #[arg(long, value_name = "NAME|BORDER|none", value_parser = crate::borders::Choice::parse, help_heading = "Output")]
    pub border: Option<crate::borders::Choice>,
    /// Only on this recipe's files; repeat for several
    ///
    /// Put the roll's border on this recipe's files alone; repeat for
    /// several. Without it, on those of every recipe but the DNG ones
    #[arg(long, value_name = "RECIPE", hide_short_help = true, help_heading = "Output")]
    pub border_on: Vec<String>,
    /// The positives' names, such as {number}-{frame}
    ///
    /// The positives' names, written to a folder: {number} (the roll's
    /// number in roll.toml, else its folder's name), {frame} (01, 02…),
    /// {roll} (the scans' folder), {scan} (the scan's file name), {film},
    /// {camera}, {date} (roll.toml's; left out with what separates them when it
    /// does not say), {recipe} (the export's); default
    /// {number}-{frame}, as 2026-06-01.jpg
    #[arg(long, value_name = "TEMPLATE", value_parser = crate::files::parse_name, help_heading = "Output")]
    pub name: Option<String>,
    /// Export by this recipe (see `plenka recipes`); repeat for several
    ///
    /// Export by this recipe (of the user's recipes.toml: tiff, jpeg, dng
    /// unless it says otherwise), into its folder of the roll; repeat for
    /// several. Without it nor -o, the roll's, else the default ones
    #[arg(long, value_name = "RECIPE", help_heading = "Output")]
    pub export: Vec<String>,
    /// Sign the positives (see `plenka signatures`), or none
    ///
    /// Lay this signature over the positives (one of the user's
    /// signatures.toml), or none. Written by -o or by the recipes (see
    /// --signature-on). Never on DNG
    #[arg(long, value_name = "NAME|none", help_heading = "Output")]
    pub signature: Option<String>,
    /// Only on this recipe's files; repeat for several
    ///
    /// Lay the roll's signature over this recipe's files alone; repeat for
    /// several. Without it, over those of every recipe but the DNG ones
    #[arg(long, value_name = "RECIPE", hide_short_help = true, help_heading = "Output")]
    pub signature_on: Vec<String>,
    /// JPEG quality (1-100)
    #[arg(long, hide_short_help = true, default_value_t = 92, value_parser = clap::value_parser!(u8).range(1..=100), help_heading = "Output")]
    pub jpeg_quality: u8,
    /// Also write a contact sheet of the roll: a PDF, one A4 page, frames as
    /// on the film (one row per strip), at real size when they fit
    #[arg(long, hide_short_help = true, value_name = "PDF", help_heading = "Contact sheet")]
    pub contact: Option<PathBuf>,
    /// Also write a contact sheet of the roll (PDF)
    ///
    /// Also write the contact sheet as <number>-contact.pdf in the roll's
    /// folder, or next to the positives of -o; <number>: the roll's in
    /// roll.toml, else its folder's name (--contact names the file instead)
    #[arg(long, help_heading = "Contact sheet")]
    pub contact_sheet: bool,
    /// Roll information for the contact sheet (camera, film, development,
    /// notes per frame…): a TOML file; default: roll.toml next to the scans
    #[arg(long, hide_short_help = true, value_name = "TOML", help_heading = "Contact sheet")]
    pub roll: Option<PathBuf>,
    /// The roll's settings file (default: plenka.toml next to the scans)
    ///
    /// The roll's settings: a TOML file of these options for the roll, and
    /// [frames.N] tables for a frame's own; default: plenka.toml next to
    /// the scans. Options given here override the file's roll settings
    #[arg(long, value_name = "TOML", help_heading = "Output")]
    pub settings: Option<PathBuf>,
    /// Frames per strip on the contact sheet, for scans that do not record
    /// their place in the holder (made before plenka recorded it); default:
    /// from the frame size (6 for 24x36, 12 for half frames, 3 for 6x7…)
    #[arg(long, hide_short_help = true, value_name = "N", value_parser = clap::value_parser!(u16).range(1..), help_heading = "Contact sheet")]
    pub contact_row: Option<u16>,
    /// Turn the strips on the contact sheet: 0 as scanned (frame 1 on the
    /// left), 180 upside down (frame 1 on the right), auto: 180 when most
    /// frames are brighter at the bottom (sky, lit ceilings are usually on top)
    #[arg(long, hide_short_help = true, value_enum, default_value_t = ContactTurn::Auto, value_name = "TURN", help_heading = "Contact sheet")]
    pub contact_turn: ContactTurn,
    /// The contact sheet's page: A4 portrait or landscape; auto: the one
    /// where the frames are drawn larger (portrait when equal)
    #[arg(long, hide_short_help = true, value_enum, default_value_t = ContactPage::Auto, value_name = "PAGE", help_heading = "Contact sheet")]
    pub contact_orientation: ContactPage,
    /// Scanner black level per channel, r,g,b (what the opaque holder reads).
    /// scan-frames measures it on the preview for color negatives.
    #[arg(long, hide_short_help = true, value_parser = parse_black, help_heading = "Tone")]
    pub black: Option<[f32; 3]>,
    /// Infrared cleaning: widest defect removed, in mm
    #[arg(long, hide_short_help = true, default_value_t = 0.4, value_parser = defect_mm, help_heading = "Cleaning")]
    pub ice_width: f64,
    /// Infrared cleaning: drop in infrared that marks a defect (fraction)
    #[arg(long, hide_short_help = true, default_value_t = 0.08, value_parser = fraction_f32, help_heading = "Cleaning")]
    pub ice_threshold: f32,
    /// Warn about dusty frames: more than this percent of the frame repaired
    /// by infrared cleaning (clean rolls: 0.2-0.6%). 0 disables
    #[arg(long, hide_short_help = true, default_value_t = 1.5, value_parser = non_negative_f64, help_heading = "Cleaning")]
    pub dust_warn: f64,
    /// Warn about dusty frames (with --dust): more than this many specks
    /// removed per cm² of film (clean rolls: about 5). 0 disables
    #[arg(long, hide_short_help = true, default_value_t = 15.0, value_parser = non_negative_f64, help_heading = "Cleaning")]
    pub dust_warn_specks: f64,
    /// A stroke that covers a defect with a clean place; repeat for several
    ///
    /// Dust, a hair or a scratch covered by hand:
    /// heal:SIZE:x,y x,y …;from=dx,dy, in mm of the scan. SIZE is the
    /// stroke's width (at most 5), then its path (one place: a dot), and the
    /// way to the clean place its grain is taken from; the tone stays that
    /// of its surroundings. Without from, it is filled from around it.
    /// clone:… copies the source as it is. feather=0..1: how soft the edge
    /// is (0.3). Best set for one frame, in plenka.toml. Not on DNG
    #[arg(long, hide_short_help = true, value_name = "STROKE", value_parser = parse_stamp, help_heading = "Cleaning")]
    pub retouch: Vec<plenka_filmscan::retouch::Stamp>,
    /// Remove dust specks, without an infrared pass
    ///
    /// Remove dust specks from the positive (B&W, and color scans without
    /// an infrared pass: small specks on even areas only). Not on DNG
    #[arg(long, help_heading = "Cleaning")]
    pub dust: bool,
    #[command(flatten)]
    pub dust_args: DustArgs,
}

#[derive(clap::Args, Clone)]
pub struct DustArgs {
    /// Largest speck removed, in mm (color: 0.15 at most)
    #[arg(long, hide_short_help = true, default_value_t = 0.5, value_parser = defect_mm, help_heading = "Cleaning")]
    pub dust_size: f64,
    /// Detection threshold (higher removes less), in multiples of the local texture
    #[arg(long, hide_short_help = true, default_value_t = 6.0, value_parser = positive_f32, help_heading = "Cleaning")]
    pub dust_strength: f32,
    /// Required contrast over the speck's surroundings, in their standard deviations
    /// (higher spares more image highlights; 0 disables)
    #[arg(long, hide_short_help = true, default_value_t = 12.0, value_parser = non_negative_f32, help_heading = "Cleaning")]
    pub dust_uniformity: f32,
}

impl ConvertArgs {
    /// Rotation of the `i`th frame given (0-based), numbered `number` on
    /// the roll: its `number=` entry, else its place in the list, or the
    /// list's last entry.
    pub fn rotation(&self, i: usize, number: u32) -> Rotate {
        if let Some(r) = self.rotate.iter().find_map(|e| match *e {
            RotateEntry::Frame(n, r) if n == number => Some(r),
            _ => None,
        }) {
            return r;
        }
        let list: Vec<Rotate> = self.rotate.iter().filter_map(|e| if let RotateEntry::At(r) = *e { Some(r) } else { None }).collect();
        list.get(i).or(list.last()).copied().unwrap_or(Rotate::Auto)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum OutFormat {
    Tiff,
    Jpeg,
    Dng,
}

impl OutFormat {
    pub fn ext(self) -> &'static str {
        match self {
            OutFormat::Tiff => "tiff",
            OutFormat::Jpeg => "jpg",
            OutFormat::Dng => "dng",
        }
    }

    /// The format of the file `p` named with `-o`, `asked` with
    /// `--format`: a name that says another format, or none plenka writes,
    /// is refused rather than written with the wrong contents.
    pub fn of_output(p: &std::path::Path, asked: Option<OutFormat>) -> anyhow::Result<OutFormat> {
        let named = match p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
            Some("tif" | "tiff") => Some(OutFormat::Tiff),
            Some("jpg" | "jpeg") => Some(OutFormat::Jpeg),
            Some("dng") => Some(OutFormat::Dng),
            Some(_) => None,
            None if asked.is_some() => asked,
            None => None,
        };
        let Some(named) = named else {
            anyhow::bail!("{}: name it .tiff, .jpg or .dng, the formats plenka writes (or end it with / for a folder)", p.display());
        };
        match asked {
            Some(a) if a != named => anyhow::bail!("{}: the format asked (--format, or `format` in plenka.toml) is {}, name it .{}", p.display(), a.ext(), a.ext()),
            _ => Ok(named),
        }
    }

    /// From a file name: .jpg/.jpeg, .dng, anything else TIFF.
    pub fn of_path(p: &std::path::Path) -> OutFormat {
        match p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
            Some("jpg" | "jpeg") => OutFormat::Jpeg,
            Some("dng") => OutFormat::Dng,
            _ => OutFormat::Tiff,
        }
    }
}

/// How TIFF and DNG files are stored: lossless (TIFF: Deflate with the
/// horizontal predictor; DNG: lossless JPEG) or uncompressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Compression {
    None,
    #[default]
    Lossless,
}

impl Compression {
    pub fn name(self) -> &'static str {
        match self {
            Compression::None => "none",
            Compression::Lossless => "lossless",
        }
    }
}

#[derive(clap::Args, Clone)]
pub struct DetectArgs {
    /// Film type: negatives have bright gaps between frames, slides dark ones
    #[arg(long, value_enum, default_value_t = FilmArg::Bw, help_heading = "Detection")]
    pub film: FilmArg,
    /// Margin around each frame in mm (negative crops inside)
    #[arg(long, default_value_t = 1.0, allow_hyphen_values = true, value_parser = finite_f64, help_heading = "Detection")]
    pub margin: f64,
    /// Shortest frame in mm
    #[arg(long, default_value_t = 15.0, value_parser = positive_f64, help_heading = "Detection")]
    pub min_frame: f64,
    /// The film's frame format: 135, half, 645, 6x6, 6x7, 4x5… or LxW in mm
    ///
    /// The film's frame format: 135, half, xpan, 645, 6x6, 6x7, 6x8, 6x9,
    /// 6x12, 6x17, sheets 4x5, 5x7, 8x10, or LxW in mm (along x across the
    /// film). Splits touching frames, keeps blank ones (numbering), sets the
    /// width; with --convert, the picture size for the crop
    #[arg(long, value_parser = parse_frame_size, help_heading = "Detection")]
    pub frame_size: Option<plenka_filmscan::frames::FrameSize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum ContactTurn {
    Auto,
    #[value(name = "0")]
    None,
    #[value(name = "180")]
    Half,
}

/// The contact sheet's page orientation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum ContactPage {
    Auto,
    Portrait,
    Landscape,
}

/// What the conversion makes of a roll.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum RollFilm {
    /// Negatives, inverted
    #[default]
    #[value(aliases = ["color", "bw"])]
    Negative,
    /// Slides (positive film): exposed, not inverted
    Slide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum FilmArg {
    /// B&W negatives, scanned as raw transmission
    Bw,
    /// Color negatives: the scanner exposes each channel for the orange mask
    Color,
    /// Slides (positive film)
    Slide,
}

impl FilmArg {
    pub fn roll(self) -> RollFilm {
        if self == FilmArg::Slide { RollFilm::Slide } else { RollFilm::Negative }
    }

    /// What the scanner is told: per-channel exposure only for the orange
    /// mask of color negatives; the rest is raw transmission (the inversion
    /// is ours).
    pub fn film_type(self) -> plenka_drivers::esci::job::FilmType {
        match self {
            FilmArg::Color => plenka_drivers::esci::job::FilmType::Negative,
            FilmArg::Bw | FilmArg::Slide => plenka_drivers::esci::job::FilmType::Positive,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum ModeArg {
    Color,
    Gray,
}

impl ModeArg {
    /// The scan format for this mode at `depth` bits (8 or 16).
    pub fn format(self, depth: u8) -> plenka_drivers::esci::job::ColorFormat {
        use plenka_drivers::esci::job::ColorFormat::*;
        match (self, depth) {
            (ModeArg::Color, 8) => Rgb24,
            (ModeArg::Color, _) => Rgb48,
            (ModeArg::Gray, 8) => Gray8,
            (ModeArg::Gray, _) => Gray16,
        }
    }
}

/// `--color-space`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum ColorSpaceArg {
    Srgb,
    AdobeRgb,
    Prophoto,
}

impl ColorSpaceArg {
    pub fn space(self) -> plenka_filmscan::color::Space {
        match self {
            ColorSpaceArg::Srgb => plenka_filmscan::color::Space::Srgb,
            ColorSpaceArg::AdobeRgb => plenka_filmscan::color::Space::AdobeRgb,
            ColorSpaceArg::Prophoto => plenka_filmscan::color::Space::ProPhoto,
        }
    }
}

/// `--crop`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum CropArg {
    Auto,
    None,
}

/// `--first`: a frame number, or after the frames already scanned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstArg {
    Number(u32),
    Next,
}

/// `--extra`: a reduced copy of each positive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extra {
    pub format: OutFormat,
    pub long_edge: u32,
}

/// What `--frame-exposure` is by default, on negatives; slides have 0.
pub const FRAME_EXPOSURE: f32 = 0.5;

/// `--exposure`: `None` is automatic.
#[derive(Debug, Clone, Copy)]
pub struct ExposureArg(pub Option<f32>);

/// `--base`: one transmission (gray) or one per channel (color).
#[derive(Debug, Clone)]
pub struct BaseArg(pub Vec<f32>);

/// `--black-point`, `--white-point`: a density above the base, one for
/// every channel or one per channel; `None` is automatic.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PointArg(pub Option<Vec<f32>>);

/// `--ratio`: the picture's proportions.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Ratio {
    /// The picture as found or set by hand.
    #[default]
    Free,
    /// Cut to `value`, long side over short (1 or more), written `text`.
    Fixed { text: String, value: f64 },
}

impl Ratio {
    /// Long side over short, if fixed.
    pub fn value(&self) -> Option<f64> {
        match self {
            Ratio::Free => None,
            Ratio::Fixed { value, .. } => Some(*value),
        }
    }
}

/// `--perspective`: the camera's tilt, taken out.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Perspective {
    /// The picture as it is.
    #[default]
    None,
    /// Found on the frame ([`plenka_filmscan::upright::find`]).
    Auto,
    /// Degrees up and right on the scan; the focal length, if given.
    Tilt { vertical: f64, horizontal: f64, focal: Option<f64> },
}

impl Perspective {
    /// What the correction takes, when it is given.
    pub fn tilt(&self) -> Option<plenka_filmscan::perspective::Tilt> {
        match *self {
            Perspective::None | Perspective::Auto => None,
            Perspective::Tilt { vertical, horizontal, focal } => Some(plenka_filmscan::perspective::Tilt { vertical, horizontal, focal: focal.unwrap_or(plenka_filmscan::perspective::FOCAL) }),
        }
    }
}

/// One `--rotate` entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rotate {
    Angle(u16),
    Auto,
}

/// One `--rotate` list entry: in order, or for frame N (`N=angle`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RotateEntry {
    At(Rotate),
    Frame(u32, Rotate),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testcli;
    use clap::Parser;

    fn convert(extra: &[&str]) -> Result<ConvertArgs, clap::Error> {
        testcli::Convert::try_parse_from([&["convert", "i.tiff", "-o", "o.tiff"][..], extra].concat()).map(|c| c.convert)
    }

    fn scan(extra: &[&str]) -> Result<ScanArgs, clap::Error> {
        testcli::Scan::try_parse_from([&["scan"][..], extra].concat()).map(|s| s.args)
    }

    fn scan_frames(extra: &[&str]) -> Result<ScanFramesArgs, clap::Error> {
        testcli::ScanFrames::try_parse_from([&["scan-frames"][..], extra].concat()).map(|s| s.args)
    }

    #[test]
    fn rotation_per_frame() {
        use Rotate::{Angle, Auto};
        let a = convert(&["--rotate", "180,90"]).unwrap();
        assert_eq!((a.rotation(0, 1), a.rotation(1, 2), a.rotation(5, 6)), (Angle(180), Angle(90), Angle(90)));
        // One frame corrected by its number, the others in order.
        let a = convert(&["--rotate", "auto,10=270,12=auto,180"]).unwrap();
        assert_eq!([a.rotation(0, 9), a.rotation(1, 10), a.rotation(2, 11), a.rotation(3, 12)], [Auto, Angle(270), Angle(180), Auto]);
        // Only `number=` entries: the others are turned automatically.
        assert_eq!(convert(&["--rotate", "3=90"]).unwrap().rotation(0, 1), Auto);
        assert_eq!(convert(&[]).unwrap().rotation(0, 1), Auto, "the default");
        assert!(parse_rotate_entry("0=90").is_err() && parse_rotate_entry("3=45").is_err());
        assert_eq!(parse_rotation("auto"), Ok(Auto));
        assert!(parse_rotation("45").is_err());
        assert!(convert(&["--rotate", "45"]).is_err());
    }

    #[test]
    fn option_ranges() {
        let ok = |extra: &[&str]| convert(extra).is_ok();
        assert!(ok(&["--base", "0.8"]) && ok(&["--base", "0.34,0.23,0.17"]));
        assert!(!ok(&["--base", "0.3,0.2"]) && !ok(&["--base", "0"]) && !ok(&["--base", "1.5"]));
        assert!(ok(&["--black", "0.0006,0.0013,0.0019"]) && !ok(&["--black", "1,1,1"]) && !ok(&["--black", "-0.1,0,0"]));
        assert!(ok(&["--balance-shadows", "-0.2,0,1"]) && !ok(&["--balance-shadows", "0,1.5,0"]) && !ok(&["--balance-highlights", "0.1"]));
        assert!(ok(&["--shoulder", "1"]) && !ok(&["--shoulder", "1.5"]) && !ok(&["--neutral-mids", "-1"]));
        assert!(ok(&["--restore", "1"]) && !ok(&["--restore", "1.5"]) && !ok(&["--restore", "-0.1"]));
        assert!(!ok(&["--film-gamma", "0"]) && !ok(&["--black-clip", "60"]) && !ok(&["--white-clip", "-1"]));
        assert!(!ok(&["--ice-width", "0"]) && !ok(&["--dust-size", "nan"]) && !ok(&["--exposure", "inf"]));
        assert!(ok(&["--exposure", "-0.5"]) && ok(&["--dust-warn", "0"]) && !ok(&["--dust-warn", "-1"]));
        assert!(ok(&["--contrast", "-1.5"]) && ok(&["--contrast", "4"]) && !ok(&["--contrast", "4.1"]) && !ok(&["--contrast", "-1.6"]) && ok(&["--clarity", "1"]) && !ok(&["--clarity", "1.1"]) && !ok(&["--jpeg-quality", "0"]));
        assert!(ok(&["--vignette", "-3"]) && ok(&["--vignette", "0.5"]) && !ok(&["--vignette", "3.1"]) && !ok(&["--vignette", "nan"]));
        assert!(ok(&["--vignette-size", "0"]) && !ok(&["--vignette-size", "1.1"]) && !ok(&["--vignette-size", "-0.1"]));
        let scan = |extra: &[&str]| scan(extra).is_ok();
        assert!(scan(&["--area", "0,12.5,36,24"]) && scan(&["--focus", "-1.5"]) && scan(&["--focus", "6"]));
        for bad in ["nan,0,1,1", "0,0,inf,1", "-1,0,1,1", "0,0,0,1", "0,0,1", "a,b,c,d"] {
            assert!(!scan(&["--area", bad]), "--area {bad}");
        }
        assert!(!scan(&["--focus", "7"]) && !scan(&["--focus", "-2.5"]));
        assert!(!scan(&["--depth", "12"]) && !scan(&["--samples", "5"]));
        let frames = |extra: &[&str]| scan_frames(extra).is_ok();
        assert!(frames(&["--margin", "-2"]) && !frames(&["--margin", "nan"]));
        assert!(!frames(&["--min-frame", "0"]) && !frames(&["--min-frame", "-5"]));
        assert!(frames(&["--preview-resolution", "800"]) && !frames(&["--preview-resolution", "150"]));
    }

    #[test]
    fn output_formats() {
        use std::path::Path;
        assert_eq!(OutFormat::of_path(Path::new("a.JPEG")), OutFormat::Jpeg);
        assert_eq!(OutFormat::of_path(Path::new("a.jpg")), OutFormat::Jpeg);
        assert_eq!(OutFormat::of_path(Path::new("a.dng")), OutFormat::Dng);
        assert_eq!(OutFormat::of_path(Path::new("a.tif")), OutFormat::Tiff);
        assert_eq!(OutFormat::of_path(Path::new("dir/")), OutFormat::Tiff);
        // A file named with -o: only what its name says.
        let named = |p: &str, f| OutFormat::of_output(Path::new(p), f).ok();
        assert_eq!((named("a.JPG", None), named("a.tif", None)), (Some(OutFormat::Jpeg), Some(OutFormat::Tiff)));
        assert_eq!((named("a.png", None), named("a", None), named("a.png", Some(OutFormat::Tiff))), (None, None, None));
        assert_eq!((named("a", Some(OutFormat::Dng)), named("a.jpg", Some(OutFormat::Tiff))), (Some(OutFormat::Dng), None));
        assert!(parse_tiff_path("a.tiff").is_ok() && parse_tiff_path("a").is_ok() && parse_tiff_path("a.png").is_err());
        assert_eq!([OutFormat::Tiff, OutFormat::Jpeg, OutFormat::Dng].map(OutFormat::ext), ["tiff", "jpg", "dng"]);
    }

    /// Split a command line the way a shell does, for single quotes and
    /// backslashes only.
    fn split(s: &str) -> Vec<String> {
        let (mut words, mut cur, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            match c {
                '\'' => quoted = !quoted,
                '\\' if !quoted => cur.extend(chars.next()),
                ' ' if !quoted => {
                    if any {
                        words.push(std::mem::take(&mut cur));
                    }
                    any = false;
                    continue;
                }
                _ => cur.push(c),
            }
            any = true;
        }
        if any {
            words.push(cur);
        }
        words
    }

    #[test]
    fn rescan_command_parses_back() {
        let a = ScanArgs {
            device: DeviceArgs { device: Some("04b8:0151".into()) },
            output: "my roll/it's-03.tiff".into(),
            resolution: 3200,
            source: SourceArg::Holder,
            mode: ModeArg::Color,
            depth: 16,
            area: Some((12.04, 30.0, 36.5, 24.25)),
            gamma: Some(GammaArg::G18),
            film: Some(FilmArg::Color),
            focus: Some(-1.5),
            ice: true,
            ir_depth: 16,
            samples: 2,
            compression: Compression::None,
        };
        let line = a.command_line();
        let words = split(&line);
        assert_eq!(&words[..2], ["plenka", "scan"]);
        let b = testcli::Scan::try_parse_from(&words[1..]).unwrap_or_else(|e| panic!("{line}: {e}")).args;
        assert_eq!(b.command_line(), line);
        assert_eq!(b.output, a.output);
        assert_eq!((b.resolution, b.depth, b.ir_depth, b.samples, b.focus, b.ice), (3200, 16, 16, 2, Some(-1.5), true));
        assert_eq!(b.compression, Compression::None);
        assert_eq!(b.area, Some((12.0, 30.0, 36.5, 24.2)), "the area is printed to 0.1 mm");
        assert!(b.film == Some(FilmArg::Color) && b.gamma == Some(GammaArg::G18) && b.source == SourceArg::Holder);
        // The defaults are left out.
        let plain = scan(&[]).unwrap().command_line();
        assert_eq!(plain, "plenka scan --source flatbed -r 150 --depth 8 -o scan.tiff");
    }

    #[test]
    fn options_of_the_scanner() {
        assert_eq!(scan(&["--device", "04b8:0151@1.4"]).unwrap().device.get(), Some("04b8:0151@1.4"));
        assert_eq!(scan(&[]).unwrap().device.get(), None);
        let option = |v: &str| parse_ice_rgb_option(v);
        assert_eq!((option("1"), option("4"), option("2")), (Ok(1), Ok(4), Err("1 or 4".into())));
    }
}
