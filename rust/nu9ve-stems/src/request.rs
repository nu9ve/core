//! What to separate and how: the request, and the Demucs command line for it.
use crate::runtime::Runtime;
use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

/// The four sources of most Demucs models, in Demucs' order.
pub const FOUR_STEMS: &[&str] = &["drums", "bass", "other", "vocals"];
/// `htdemucs_6s`: the four, plus guitar and piano.
pub const SIX_STEMS: &[&str] = &["drums", "bass", "other", "vocals", "guitar", "piano"];

/// A pretrained Demucs model, or another by name (a `--repo` of the app's own).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Model {
    /// Hybrid Transformer Demucs, the default.
    Htdemucs,
    /// A bag of four fine-tuned Hybrid Transformers: better, about four times slower.
    HtdemucsFt,
    /// Six sources: adds guitar and piano.
    Htdemucs6s,
    /// Hybrid Demucs v3, trained on MusDB and 800 extra songs.
    HdemucsMmi,
    /// Bags of four from the MDX challenge (`_q`: quantized).
    Mdx,
    MdxExtra,
    MdxQ,
    MdxExtraQ,
    /// Any other name, passed as is to `-n`. Its sources and bag size are unknown.
    Named(String),
}

impl Model {
    pub fn from_name(name: &str) -> Self {
        match name {
            "htdemucs" => Model::Htdemucs,
            "htdemucs_ft" => Model::HtdemucsFt,
            "htdemucs_6s" => Model::Htdemucs6s,
            "hdemucs_mmi" => Model::HdemucsMmi,
            "mdx" => Model::Mdx,
            "mdx_extra" => Model::MdxExtra,
            "mdx_q" => Model::MdxQ,
            "mdx_extra_q" => Model::MdxExtraQ,
            other => Model::Named(other.to_owned()),
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Model::Htdemucs => "htdemucs",
            Model::HtdemucsFt => "htdemucs_ft",
            Model::Htdemucs6s => "htdemucs_6s",
            Model::HdemucsMmi => "hdemucs_mmi",
            Model::Mdx => "mdx",
            Model::MdxExtra => "mdx_extra",
            Model::MdxQ => "mdx_q",
            Model::MdxExtraQ => "mdx_extra_q",
            Model::Named(name) => name,
        }
    }

    /// The sources it writes, in Demucs' order; `None` for a [`Model::Named`].
    pub fn sources(&self) -> Option<&'static [&'static str]> {
        match self {
            Model::Htdemucs6s => Some(SIX_STEMS),
            Model::Named(_) => None,
            _ => Some(FOUR_STEMS),
        }
    }

    /// How many models it runs, one progress bar each (Demucs also says so on stdout, and the
    /// progress reader believes that line over this number).
    pub fn bag(&self) -> usize {
        match self {
            Model::HtdemucsFt | Model::Mdx | Model::MdxExtra | Model::MdxQ | Model::MdxExtraQ => 4,
            _ => 1,
        }
    }
}

/// Which stems come out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stems {
    /// Every source of the model.
    All,
    /// `--two-stems <name>`: that source and `no_<name>`, the rest mixed together.
    Two(String),
}

/// The files Demucs writes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Format {
    /// 16-bit WAV, Demucs' default.
    Wav,
    WavInt24,
    WavFloat32,
    /// `--mp3 --mp3-bitrate <kbps>`.
    Mp3 {
        bitrate_kbps: u32,
    },
    Flac,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Wav | Format::WavInt24 | Format::WavFloat32 => "wav",
            Format::Mp3 { .. } => "mp3",
            Format::Flac => "flac",
        }
    }
}

/// `-d`: where PyTorch runs the model. Without one, Demucs picks CUDA when it has it, else the CPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Cpu,
    Mps,
    Cuda,
}

impl Device {
    pub fn name(self) -> &'static str {
        match self {
            Device::Cpu => "cpu",
            Device::Mps => "mps",
            Device::Cuda => "cuda",
        }
    }
}

/// One file to separate.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub input: PathBuf,
    /// `-o`: Demucs writes into `<output>/<model>/`. Best a fresh folder of the app's, which then
    /// moves the stems where they belong.
    pub output: PathBuf,
    pub model: Model,
    pub stems: Stems,
    pub format: Format,
    pub device: Option<Device>,
    /// `--segment`: seconds per chunk; less memory, more seams. Transformer models allow at most 7.
    pub segment: Option<u32>,
    /// `-j`: parallel jobs; multiplies memory.
    pub jobs: Option<u32>,
    /// `--shifts`: random shifts averaged; each one is another full pass and another progress bar.
    pub shifts: Option<u32>,
    /// `--overlap` between chunks, from 0 up to (not including) 1; Demucs' default is 0.25.
    pub overlap: Option<f64>,
    /// `--repo`: a folder of models, so nothing is downloaded.
    pub repo: Option<PathBuf>,
}

/// Why a [`Request`] cannot be run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestError {
    /// The two-stems name is not a plain name, or not a source of the model.
    TwoStems,
    /// `segment`, `jobs`, `shifts` or the MP3 bitrate is zero.
    Zero(&'static str),
    /// `overlap` is outside 0 ≤ overlap < 1.
    Overlap,
    /// The model name is empty or looks like an option.
    ModelName,
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RequestError::TwoStems => write!(f, "the two-stems source is not one of the model's"),
            RequestError::Zero(field) => write!(f, "{field} must be at least 1"),
            RequestError::Overlap => write!(f, "overlap must be at least 0 and less than 1"),
            RequestError::ModelName => write!(f, "the model name is not valid"),
        }
    }
}

impl std::error::Error for RequestError {}

impl Request {
    /// `htdemucs`, every stem, 16-bit WAV, Demucs' defaults for the rest.
    pub fn new(input: impl Into<PathBuf>, output: impl Into<PathBuf>) -> Self {
        Self {
            input: input.into(),
            output: output.into(),
            model: Model::Htdemucs,
            stems: Stems::All,
            format: Format::Wav,
            device: None,
            segment: None,
            jobs: None,
            shifts: None,
            overlap: None,
            repo: None,
        }
    }

    /// Where the stems land: `<output>/<model>/`.
    pub fn folder(&self) -> PathBuf {
        self.output.join(self.model.name())
    }

    /// The stem names that must come out, in order; `None` when the model is unknown and every
    /// source is asked for.
    pub fn expected(&self) -> Option<Vec<String>> {
        match &self.stems {
            Stems::Two(name) => Some(vec![name.clone(), format!("no_{name}")]),
            Stems::All => self
                .model
                .sources()
                .map(|sources| sources.iter().map(|&source| source.to_owned()).collect()),
        }
    }

    /// The file of one stem: `<output>/<model>/<stem>.<extension>`.
    pub fn stem_path(&self, stem: &str) -> PathBuf {
        self.folder()
            .join(format!("{stem}.{}", self.format.extension()))
    }

    /// How many progress bars the run draws: one per model of the bag and per shift.
    pub fn bars(&self) -> usize {
        self.model.bag() * self.passes()
    }

    pub(crate) fn passes(&self) -> usize {
        self.shifts.map_or(1, |shifts| shifts.max(1) as usize)
    }

    pub fn validate(&self) -> Result<(), RequestError> {
        let model = self.model.name();
        if model.is_empty() || model.starts_with('-') || !plain(model) {
            return Err(RequestError::ModelName);
        }
        if let Stems::Two(name) = &self.stems {
            let known = self
                .model
                .sources()
                .is_none_or(|sources| sources.contains(&name.as_str()));
            if !plain(name) || name.starts_with('-') || !known {
                return Err(RequestError::TwoStems);
            }
        }
        for (field, value) in [
            ("segment", self.segment),
            ("jobs", self.jobs),
            ("shifts", self.shifts),
        ] {
            if value == Some(0) {
                return Err(RequestError::Zero(field));
            }
        }
        if let Format::Mp3 { bitrate_kbps: 0 } = self.format {
            return Err(RequestError::Zero("bitrate"));
        }
        if self
            .overlap
            .is_some_and(|overlap| !(0.0..1.0).contains(&overlap))
        {
            return Err(RequestError::Overlap);
        }
        Ok(())
    }

    /// Demucs' arguments for this request, after the runtime's own. Stems are named
    /// `{stem}.{ext}` so they land straight in [`Request::folder`], whatever the input is called;
    /// the input comes after `--`, so a name that starts with `-` is still a file.
    pub fn args(&self) -> Vec<OsString> {
        let mut args: Vec<OsString> = vec!["-n".into(), self.model.name().into()];
        if let Some(repo) = &self.repo {
            args.push("--repo".into());
            args.push(repo.into());
        }
        args.push("-o".into());
        args.push(self.output.as_os_str().into());
        args.push("--filename".into());
        args.push("{stem}.{ext}".into());
        if let Stems::Two(name) = &self.stems {
            args.push("--two-stems".into());
            args.push(name.into());
        }
        match self.format {
            Format::Wav => {}
            Format::WavInt24 => args.push("--int24".into()),
            Format::WavFloat32 => args.push("--float32".into()),
            Format::Mp3 { bitrate_kbps } => {
                args.push("--mp3".into());
                args.push("--mp3-bitrate".into());
                args.push(bitrate_kbps.to_string().into());
            }
            Format::Flac => args.push("--flac".into()),
        }
        if let Some(device) = self.device {
            args.push("-d".into());
            args.push(device.name().into());
        }
        let numbers = [
            ("--segment", self.segment),
            ("--shifts", self.shifts),
            ("-j", self.jobs),
        ];
        for (flag, value) in numbers {
            if let Some(value) = value {
                args.push(flag.into());
                args.push(value.to_string().into());
            }
        }
        if let Some(overlap) = self.overlap {
            args.push("--overlap".into());
            args.push(overlap.to_string().into());
        }
        args.push("--".into());
        args.push(self.input.as_os_str().into());
        args
    }
}

/// A file or model name: no separators, no `..`, no control characters.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name
            .chars()
            .any(|c| c == '/' || c == '\\' || c == ':' || c.is_control())
}

/// The program and every argument, ready for a process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

/// The runtime's program, its own arguments, then the request's.
pub fn command(runtime: &Runtime, request: &Request) -> Invocation {
    let mut args = runtime.args.clone();
    args.extend(request.args());
    Invocation {
        program: runtime.program.clone(),
        args,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn strings(args: &[OsString]) -> Vec<&str> {
        args.iter().map(|arg| arg.to_str().unwrap()).collect()
    }

    #[test]
    fn the_default_request() {
        let request = Request::new("/music/song.flac", "/work/job");
        let invocation = command(&Runtime::python("/env/bin/python"), &request);
        assert_eq!(invocation.program, Path::new("/env/bin/python"));
        assert_eq!(
            strings(&invocation.args),
            [
                "-m",
                "demucs",
                "-n",
                "htdemucs",
                "-o",
                "/work/job",
                "--filename",
                "{stem}.{ext}",
                "--",
                "/music/song.flac"
            ]
        );
        assert_eq!(request.folder(), Path::new("/work/job/htdemucs"));
        assert_eq!(
            request.expected().unwrap(),
            ["drums", "bass", "other", "vocals"]
        );
        assert_eq!(request.bars(), 1);
        assert_eq!(request.validate(), Ok(()));
    }

    #[test]
    fn every_option() {
        let request = Request {
            model: Model::HtdemucsFt,
            stems: Stems::Two("vocals".into()),
            format: Format::Mp3 { bitrate_kbps: 320 },
            device: Some(Device::Mps),
            segment: Some(7),
            jobs: Some(2),
            shifts: Some(2),
            overlap: Some(0.1),
            repo: Some("/models".into()),
            ..Request::new("-odd name.wav", "/work/job")
        };
        let invocation = command(&Runtime::executable("/bin/demucs"), &request);
        assert_eq!(
            strings(&invocation.args),
            [
                "-n",
                "htdemucs_ft",
                "--repo",
                "/models",
                "-o",
                "/work/job",
                "--filename",
                "{stem}.{ext}",
                "--two-stems",
                "vocals",
                "--mp3",
                "--mp3-bitrate",
                "320",
                "-d",
                "mps",
                "--segment",
                "7",
                "--shifts",
                "2",
                "-j",
                "2",
                "--overlap",
                "0.1",
                "--",
                "-odd name.wav"
            ]
        );
        assert_eq!(request.expected().unwrap(), ["vocals", "no_vocals"]);
        assert_eq!(
            request.stem_path("no_vocals"),
            Path::new("/work/job/htdemucs_ft/no_vocals.mp3")
        );
        assert_eq!(request.bars(), 8);
        assert_eq!(request.validate(), Ok(()));
    }

    #[test]
    fn formats_and_models() {
        let flags = |format| {
            let request = Request {
                format,
                ..Request::new("in.wav", "out")
            };
            request
                .args()
                .iter()
                .filter(|arg| arg.to_str().unwrap().starts_with("--") && *arg != "--")
                .map(|arg| arg.to_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(flags(Format::Wav), ["--filename"]);
        assert_eq!(flags(Format::WavInt24), ["--filename", "--int24"]);
        assert_eq!(flags(Format::WavFloat32), ["--filename", "--float32"]);
        assert_eq!(flags(Format::Flac), ["--filename", "--flac"]);
        assert_eq!(Format::Flac.extension(), "flac");

        for name in [
            "htdemucs",
            "htdemucs_ft",
            "htdemucs_6s",
            "hdemucs_mmi",
            "mdx",
            "mdx_extra",
            "mdx_q",
            "mdx_extra_q",
            "mine",
        ] {
            assert_eq!(Model::from_name(name).name(), name);
        }
        assert_eq!(Model::Htdemucs6s.sources().unwrap().len(), 6);
        assert_eq!(Model::MdxExtraQ.bag(), 4);
        assert_eq!(Model::from_name("mine").sources(), None);
        let unknown = Request {
            model: Model::from_name("mine"),
            ..Request::new("in.wav", "out")
        };
        assert_eq!(unknown.expected(), None);
        let two = Request {
            stems: Stems::Two("anything".into()),
            ..unknown
        };
        assert_eq!(two.validate(), Ok(()));
    }

    #[test]
    fn bad_requests() {
        let base = Request::new("in.wav", "out");
        let bad = |request: Request| request.validate().unwrap_err();
        assert_eq!(
            bad(Request {
                stems: Stems::Two("guitar".into()),
                ..base.clone()
            }),
            RequestError::TwoStems
        );
        assert_eq!(
            bad(Request {
                stems: Stems::Two("../vocals".into()),
                model: Model::from_name("mine"),
                ..base.clone()
            }),
            RequestError::TwoStems
        );
        assert_eq!(
            bad(Request {
                segment: Some(0),
                ..base.clone()
            }),
            RequestError::Zero("segment")
        );
        assert_eq!(
            bad(Request {
                format: Format::Mp3 { bitrate_kbps: 0 },
                ..base.clone()
            }),
            RequestError::Zero("bitrate")
        );
        assert_eq!(
            bad(Request {
                overlap: Some(1.0),
                ..base.clone()
            }),
            RequestError::Overlap
        );
        assert_eq!(
            bad(Request {
                model: Model::from_name("--help"),
                ..base.clone()
            }),
            RequestError::ModelName
        );
        assert_eq!(
            bad(Request {
                model: Model::from_name("a/b"),
                ..base
            }),
            RequestError::ModelName
        );
    }
}
