//! Command-line argument types shared by several commands.


#[derive(Clone, Copy, clap::ValueEnum)]
pub(crate) enum SourceArg {
    Flatbed,
    /// Transparency unit, area 1: film holders (V850: focus at 2.5 mm)
    Tpu,
    /// Transparency unit, area 2: film on the glass (V850: focus at 0.0 mm)
    Tpu2,
}

#[derive(clap::Args, Clone)]
pub(crate) struct ConvertArgs {
    /// Film base transmission (0..1); default: estimated on the frames (median over a roll)
    #[arg(long)]
    pub(crate) base: Option<f32>,
    /// Film contrast: about 0.55-0.7 for normal development (lower = more contrast)
    #[arg(long, default_value_t = 0.6)]
    pub(crate) film_gamma: f32,
    /// Percent of pixels clipped to black
    #[arg(long, default_value_t = 0.1)]
    pub(crate) black_clip: f64,
    /// Percent of pixels clipped to white
    #[arg(long, default_value_t = 0.1)]
    pub(crate) white_clip: f64,
    /// Exposure of the positive: auto (log-average at 18% grey) or stops,
    /// where 0 puts white on the brightest highlight
    #[arg(long, default_value = "auto", value_parser = parse_exposure, allow_hyphen_values = true)]
    pub(crate) exposure: ExposureArg,
    /// Highlight shoulder knee (0..1): highlights above it roll off to white
    /// instead of clipping; 1 disables it
    #[arg(long, default_value_t = 0.6)]
    pub(crate) shoulder: f32,
    /// Color: 0..1, how much the per-channel contrast is set to make the
    /// near-gray midtones neutral instead of following the film's density
    /// ranges (removes a cast in the midtones, e.g. on Portra); 0 disables
    #[arg(long, default_value_t = 1.0)]
    pub(crate) neutral_mids: f32,
    /// Color correction in stops per channel, r,g,b, on top of the automatic
    /// balance (e.g. 0,-0.2,0 removes green; +0.1,0,-0.1 warms)
    #[arg(long, value_parser = parse_rgb, allow_hyphen_values = true)]
    pub(crate) balance: Option<[f32; 3]>,
    /// Mirror the positive left-right before rotating (film scanned emulsion
    /// side up: text reads backwards)
    #[arg(long)]
    pub(crate) mirror: bool,
    /// Analyse and render each frame on its own instead of the whole roll
    /// with one film base, color balance and exposure
    #[arg(long)]
    pub(crate) per_frame: bool,
    /// Rotate the positive clockwise by 0, 90, 180 or 270 degrees. A list
    /// (180,90,180) gives one angle per frame; the last one repeats.
    #[arg(long, default_value = "0", value_delimiter = ',', value_parser = parse_rotation)]
    pub(crate) rotate: Vec<u16>,
    /// Bits per sample of a TIFF positive
    #[arg(long = "out-depth", default_value_t = 16, value_parser = parse_depth)]
    pub(crate) out_depth: u8,
    /// Positive file format; by default taken from the -o file name, else
    /// TIFF. dng: linear DNG before the tone curve (exposure as
    /// BaselineExposure, 1 stop of headroom), for raw converters
    #[arg(long, value_enum)]
    pub(crate) format: Option<OutFormat>,
    /// JPEG quality (1-100)
    #[arg(long, default_value_t = 92, value_parser = clap::value_parser!(u8).range(1..=100))]
    pub(crate) jpeg_quality: u8,
    /// Scanner black level per channel, r,g,b (what the opaque holder reads).
    /// scan-frames measures it on the preview for color negatives.
    #[arg(long, value_parser = parse_rgb)]
    pub(crate) black: Option<[f32; 3]>,
    /// Infrared cleaning: widest defect removed, in mm
    #[arg(long, default_value_t = 0.4)]
    pub(crate) ice_width: f64,
    /// Infrared cleaning: drop in infrared that marks a defect (fraction)
    #[arg(long, default_value_t = 0.08)]
    pub(crate) ice_threshold: f32,
    /// Remove dust specks from the positive (gray scans, no infrared)
    #[arg(long)]
    pub(crate) dust: bool,
    #[command(flatten)]
    pub(crate) dust_args: DustArgs,
}

#[derive(clap::Args, Clone)]
pub(crate) struct DustArgs {
    /// Largest speck removed, in mm
    #[arg(long, default_value_t = 0.5)]
    pub(crate) dust_size: f64,
    /// Detection threshold (higher removes less), in multiples of the local texture
    #[arg(long, default_value_t = 6.0)]
    pub(crate) dust_strength: f32,
    /// Required contrast over the speck's surroundings, in their standard deviations
    /// (higher spares more image highlights; 0 disables)
    #[arg(long, default_value_t = 12.0)]
    pub(crate) dust_uniformity: f32,
}

impl ConvertArgs {
    /// Rotation of frame `i` (0-based): its entry, or the last one.
    pub(crate) fn rotation(&self, i: usize) -> u16 {
        self.rotate.get(i).or(self.rotate.last()).copied().unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum OutFormat {
    Tiff,
    Jpeg,
    Dng,
}

impl OutFormat {
    pub(crate) fn ext(self) -> &'static str {
        match self {
            OutFormat::Tiff => "tiff",
            OutFormat::Jpeg => "jpg",
            OutFormat::Dng => "dng",
        }
    }

    /// From a file name: .jpg/.jpeg, .dng, anything else TIFF.
    pub(crate) fn of_path(p: &std::path::Path) -> OutFormat {
        match p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
            Some("jpg" | "jpeg") => OutFormat::Jpeg,
            Some("dng") => OutFormat::Dng,
            _ => OutFormat::Tiff,
        }
    }
}

#[derive(clap::Args, Clone)]
pub(crate) struct DetectArgs {
    /// Film type: negatives have bright gaps between frames, slides dark ones
    #[arg(long, value_enum, default_value_t = FilmArg::Negative)]
    pub(crate) film: FilmArg,
    /// Margin around each frame in mm (negative crops inside)
    #[arg(long, default_value_t = 1.0, allow_hyphen_values = true)]
    pub(crate) margin: f64,
    /// Shortest frame in mm
    #[arg(long, default_value_t = 15.0)]
    pub(crate) min_frame: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum FilmArg {
    /// Slides
    Positive,
    /// Negatives (scan-frames: B&W, scanned as raw transmission)
    Negative,
    /// Color negatives: the scanner exposes each channel for the orange mask
    ColorNegative,
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub(crate) enum ModeArg {
    Color,
    Gray,
}

pub(crate) fn parse_depth(s: &str) -> std::result::Result<u8, String> {
    match s {
        "8" => Ok(8),
        "16" => Ok(16),
        _ => Err("depth must be 8 or 16".into()),
    }
}

/// `--exposure`: `None` is automatic.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ExposureArg(pub(crate) Option<f32>);

pub(crate) fn parse_exposure(s: &str) -> std::result::Result<ExposureArg, String> {
    if s == "auto" {
        return Ok(ExposureArg(None));
    }
    s.parse::<f32>().map(|v| ExposureArg(Some(v))).map_err(|_| "exposure must be auto or a number of stops".to_string())
}

pub(crate) fn parse_rgb(s: &str) -> std::result::Result<[f32; 3], String> {
    let v: Vec<f32> = s.split(',').map(|p| p.trim().parse::<f32>()).collect::<std::result::Result<_, _>>().map_err(|e| e.to_string())?;
    <[f32; 3]>::try_from(v).map_err(|_| "expected r,g,b".to_string())
}

pub(crate) fn parse_rotation(s: &str) -> std::result::Result<u16, String> {
    match s.parse::<u16>() {
        Ok(r @ (0 | 90 | 180 | 270)) => Ok(r),
        _ => Err("rotation must be 0, 90, 180 or 270".into()),
    }
}

pub(crate) fn parse_area(s: &str) -> std::result::Result<(f64, f64, f64, f64), String> {
    let v: Vec<f64> = s.split(',').map(|x| x.trim().parse::<f64>()).collect::<std::result::Result<_, _>>()
        .map_err(|e| e.to_string())?;
    match v[..] {
        [l, t, w, h] => Ok((l, t, w, h)),
        _ => Err("expected left,top,width,height in mm".into()),
    }
}
