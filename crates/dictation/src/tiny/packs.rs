//! The files of TinyASR. Each knows one or more languages and is downloaded once,
//! when the first of them is wanted. Every app uses the same ones.
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Read as _, Write as _},
    path::{Path, PathBuf},
    sync::Mutex,
    thread,
};

use fetch::fetch;
use flate2::read::GzDecoder;
use sha2::{Digest as _, Sha256};

use crate::Problem;

/// Ours, with the files of that revision as TelegramMessenger/TinyASR published them
/// on Hugging Face.
const SOURCE: &str = "https://gpui-web.synckhub.com/dictation";
const REVISION: &str = "0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239";

/// Tells speech from silence, for every language.
const VOICE: File<'static> = File {
    name: "silero_vad.onnx",
    sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
};

struct File<'a> {
    name: &'a str,
    /// Of the packed file, as it is downloaded.
    sha256: &'a str,
}

pub struct Pack {
    name: &'static str,
    sha256: &'static str,
    /// As tags, such as `es`.
    pub languages: &'static [&'static str],
}

/// What a session reads.
pub struct Files {
    pub speech: PathBuf,
    pub voice: PathBuf,
}

#[rustfmt::skip]
pub const PACKS: &[Pack] = &[
    Pack::new(
        "en-es-it-pt",
        "7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20",
        &["en", "es", "it", "pt"],
    ),
    Pack::new(
        "en-ru-uk",
        "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53",
        &["ru", "uk"],
    ),
    Pack::new(
        "fr-de",
        "bad824503ae2250abab9004e36e863746e540209e01200a2294314e185a6b226",
        &["fr", "de"],
    ),
    Pack::new(
        "nl-sv-no-da-is-af",
        "f3953e13b986071c11fc333ae6d9ca973fc0a67e9364fb5203e4ac7082e8d234",
        &["nl", "sv", "nb", "nn", "da", "is", "af"],
    ),
    Pack::new(
        "pl-cs-sk",
        "66ecf9a7b787e9dc77e8b1eb56357e38f309101ea8c531825b34961f8da891fd",
        &["pl", "cs", "sk"],
    ),
    Pack::new(
        "ro-sq",
        "3ded1e7a2330cf38ebabbf1521d90f91ab6f3c32fbf01be009910fc190546d91",
        &["ro", "sq"],
    ),
    Pack::new(
        "hu-fi-et",
        "1a9748a89206e1dd0d34111d36e9c26e6ce81118da9258287601adcaaebca353",
        &["hu", "fi", "et"],
    ),
    Pack::new(
        "lt-lv",
        "908d833e27a77289c20ff114b9567e45836d33eb7b79af037df649906b7d6991",
        &["lt", "lv"],
    ),
    Pack::new(
        "bg-sr-hr-bs-sl-mk",
        "5a0818f88129b4ca15a6e5684901329a056661d9b8b8025d69ac8bb242d9d189",
        &["bg", "sr", "sr-Latn", "hr", "bs", "sl", "mk"],
    ),
    Pack::new(
        "be",
        "550c75a2e67f7d9a8f9a294a30d174ea3d4e6823035ce7905581f034c406f744",
        &["be"],
    ),
    Pack::new(
        "el",
        "d3f8672c1908d2bcc34c92ee33b32ea89deea0c0e94559b923d5b4a7f3cc2361",
        &["el"],
    ),
    Pack::new(
        "tr-az",
        "8c24de3262e4615cb0734a32be7ebf9e48eaddf60d9a9bfd4f95d16bb0691a78",
        &["tr", "az"],
    ),
    Pack::new(
        "ka-hy",
        "28977ea8f4dae34968e1bc8f717dc8c34773fdbad97e5991c4fa369e22e5d73b",
        &["ka", "hy"],
    ),
    Pack::new(
        "he",
        "dcda824d137c690816796803af6dfccaab82beb3a1d9387e446803b12aa2d365",
        &["he"],
    ),
    Pack::new(
        "ar",
        "ab77dcb6a17fd2b4b0d0ecf1534f6b1147ab28dbabcd6e5a4c4340bdd5eeb4e3",
        &["ar"],
    ),
    Pack::new(
        "fa",
        "88dce8f9af55e337f325834222808017fe5764a35e5a8ac52375b4779808e71f",
        &["fa"],
    ),
    Pack::new(
        "ku",
        "142e1985f19571e75761fecd7d40d27d67f6c21090e4245cdebbb28205b08ae8",
        &["ku", "ckb"],
    ),
    Pack::new(
        "kk-ky",
        "9af0bc3bb49824d7c5e02a9f81118b19d5d8984af75479a8ab18e8e0ccc7bd12",
        &["kk", "ky"],
    ),
    Pack::new(
        "uz",
        "28593eb4d94907077162a508c3953913e25ee1ae7e1c49888812e86e4a955546",
        &["uz-Latn", "uz-Cyrl"],
    ),
    Pack::new(
        "tk",
        "17c8a03f92f6a80f3d20536fea81b685b8fe801f7b2226c767cf0f27fb27c967",
        &["tk"],
    ),
    Pack::new(
        "tg",
        "362f72d70df36b7c7dfeb78b440165d2c3035468dcb39eed0997aa371ebe2f69",
        &["tg"],
    ),
    Pack::new(
        "tt-ba",
        "3417ec872ce7cd9fff0935534a01d788d05b66d5c3e1b6c84f2b46d020442052",
        &["tt", "ba"],
    ),
    Pack::new(
        "mn",
        "4ad0c074a4996f2e7de27a96504b5967fb53dc218b1c701c7c7b34d87f50f295",
        &["mn"],
    ),
    Pack::new(
        "hi-mr-ur",
        "e3e961db0dfb0fc7508b70015280a1e7aae97d5a458840ca08b7d475e59a94ed",
        &["hi", "mr", "ur"],
    ),
    Pack::new(
        "bn",
        "acf676cdf33b97072f83224a5af7af105f1a4d86d7e448b6a4afc5d387cba791",
        &["bn"],
    ),
    Pack::new(
        "gu-bn-pa-si-or-as",
        "5199fb8981ed019731d7baa1b078043607814b9c10ee76f0ef741a4583d9c83d",
        &["gu", "pa", "si", "or", "as"],
    ),
    Pack::new(
        "ta-te-kn-ml",
        "650a602c38c3472f0edc7aed79419fa059dc1b8887dc2e49e2333503add04853",
        &["ta", "te", "kn", "ml"],
    ),
    Pack::new(
        "th-lo",
        "0293cfe94a3a344c308365e348570427d6436f7bcc737da961d69eedc4c2b7d8",
        &["th", "lo"],
    ),
    Pack::new(
        "en-km",
        "3c967ecf85208ef859f8610084df306b844f01a82f072aeda1413f960774d590",
        &["km"],
    ),
    Pack::new(
        "my",
        "d0deec7b8c745e5f66424c3b98e745d300b0c5f881372a040216dfcbdffda7ce",
        &["my"],
    ),
    Pack::new(
        "vi",
        "57435cb0ccc03aabd571b15fe550dcb5474f7abc75d4e7f541aaa7d5cf6d25fe",
        &["vi"],
    ),
    Pack::new(
        "id-ms",
        "5f4dc3a9a59b4ffbac3dfcef3cbd487c1859cb3967f38c1400e7a85230ae7eac",
        &["id", "ms"],
    ),
    Pack::new(
        "zh",
        "533cd1ccf30fc6f4e0308dfa81f80f0323bacc51a927c1850a24e7a8e176bb59",
        &["zh-Hans", "zh-Hant"],
    ),
    Pack::new(
        "yue",
        "8e7cce5aed5c546930259bb7f0eb5073b72194c2a403775b5b30e00c32fec29e",
        &["yue"],
    ),
    Pack::new(
        "ja",
        "a45ae9ceefd835f445129186d305162ee40a2c7603b2c8bd762e4a51cbb303d7",
        &["ja"],
    ),
    Pack::new(
        "ko",
        "90628502ceb88b0d06f7d47a0d01f2a2c5be7ff5df940050c8a58837396a24f0",
        &["ko"],
    ),
    Pack::new(
        "am",
        "51a75b6df8bdc1b1d220015c5a9849499dfe63b8e1c59b7e9d4fa5777f6bb827",
        &["am"],
    ),
];

/// The pack for a language and its tag there. `es-MX` finds `es`, and `zh-TW`
/// finds `zh-Hant`.
pub fn find(tag: &str) -> Option<(&'static Pack, &'static str)> {
    let mut parts = tag.split('-');
    let base = parts.next()?;
    // Norwegian is written in Bokmål unless somebody says otherwise.
    let base = if base == "no" { "nb" } else { base };
    let of_region = |region| match (base, region) {
        ("zh", "TW" | "HK" | "MO") => "Hant",
        _ => region,
    };
    let parts: Vec<_> = parts.map(of_region).collect();
    let all = PACKS
        .iter()
        .flat_map(|pack| pack.languages.iter().map(move |own| (pack, *own)));
    let own: Vec<_> = all
        .filter(|(_, own)| own.split('-').next() == Some(base))
        .collect();
    let written_so = |(_, own): &&(_, &str)| {
        let script = own.split_once('-').map(|(_, script)| script);
        script.is_some_and(|script| parts.contains(&script))
    };
    own.iter().find(written_so).or(own.first()).copied()
}

/// The downloads that are going on, and why others failed.
static DOWNLOADS: Mutex<BTreeMap<&str, Option<Problem>>> = Mutex::new(BTreeMap::new());

impl Pack {
    const fn new(
        name: &'static str,
        sha256: &'static str,
        languages: &'static [&'static str],
    ) -> Self {
        Self {
            name,
            sha256,
            languages,
        }
    }

    /// None while this computer lacks them.
    pub fn files(&self) -> Option<Files> {
        let directory = directory()?;
        let files = Files {
            speech: directory.join(format!("{}.tzf", self.name)),
            voice: directory.join(VOICE.name),
        };
        (files.speech.is_file() && files.voice.is_file()).then_some(files)
    }

    /// Goes on without who asked for it. Says why the last one failed, once.
    pub fn download(&'static self) -> Option<Problem> {
        let mut downloads = DOWNLOADS.lock().unwrap();
        let failed = match downloads.insert(self.name, None) {
            Some(None) => return None,
            last => last.flatten(),
        };
        thread::spawn(|| {
            let done = self.fetch();
            let mut downloads = DOWNLOADS.lock().unwrap();
            match done {
                Ok(()) => downloads.remove(self.name),
                Err(problem) => downloads.insert(self.name, Some(problem)),
            }
        });
        failed
    }

    fn fetch(&self) -> Result<(), Problem> {
        let directory = directory().ok_or_else(|| failed(io::ErrorKind::NotFound.into()))?;
        let speech = File {
            name: &format!("{}.tzf", self.name),
            sha256: self.sha256,
        };
        speech.fetch(&directory)?;
        VOICE.fetch(&directory)
    }
}

/// Those of another revision are beside it.
fn directory() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let data = PathBuf::from(env::var_os("HOME")?).join("Library/Application Support");
    // They are too large to follow a person to another computer.
    #[cfg(target_os = "windows")]
    let data = PathBuf::from(env::var_os("LOCALAPPDATA")?);
    Some(data.join("SynckHub Dictation").join(REVISION))
}

fn failed(error: io::Error) -> Problem {
    Problem::Other(error.to_string())
}

impl File<'_> {
    fn fetch(&self, directory: &Path) -> Result<(), Problem> {
        let path = directory.join(self.name);
        if path.is_file() {
            return Ok(());
        }
        let packed = fetch(&format!("{SOURCE}/{REVISION}/{}.gz", self.name));
        let packed = packed.map_err(|_| Problem::NoDownload)?;
        let bytes = unpack(&packed, self.sha256)?;
        write(directory, &path, &bytes).map_err(failed)
    }
}

/// Another app may be reading or writing the same one.
fn write(directory: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    file.write_all(bytes)?;
    match file.persist(path) {
        // The other app was sooner, and Windows keeps a file that is being read.
        Err(_) if path.is_file() => Ok(()),
        done => done.map(drop).map_err(|error| error.error),
    }
}

/// Only what was published is ever read.
fn unpack(packed: &[u8], sha256: &str) -> Result<Vec<u8>, Problem> {
    if format!("{:x}", Sha256::digest(packed)) != sha256 {
        return Err(Problem::Damaged);
    }
    let mut bytes = Vec::new();
    GzDecoder::new(packed)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use flate2::{Compression, write::GzEncoder};

    use sha2::{Digest as _, Sha256};

    use super::{find, unpack};

    #[test]
    fn a_language_is_found_as_the_system_writes_it() {
        let found = |tag| find(tag).map(|(pack, own)| (pack.name, own));
        for (tag, pack, own) in [
            ("es-MX", "en-es-it-pt", "es"),
            ("en", "en-es-it-pt", "en"),
            ("no-NO", "nl-sv-no-da-is-af", "nb"),
            ("nn-NO", "nl-sv-no-da-is-af", "nn"),
            ("sr-Latn-RS", "bg-sr-hr-bs-sl-mk", "sr-Latn"),
            ("sr-RS", "bg-sr-hr-bs-sl-mk", "sr"),
            ("zh-CN", "zh", "zh-Hans"),
            ("zh-TW", "zh", "zh-Hant"),
            ("zh-Hant-HK", "zh", "zh-Hant"),
        ] {
            assert_eq!(found(tag), Some((pack, own)), "{tag}");
        }
        assert_eq!(found("ca-ES"), None);
    }

    #[test]
    fn a_download_that_is_not_what_was_published_is_refused() {
        let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
        packed.write_all(b"words").unwrap();
        let mut packed = packed.finish().unwrap();
        let sha256 = format!("{:x}", Sha256::digest(&packed));
        assert_eq!(unpack(&packed, &sha256).unwrap(), b"words");
        packed.push(0);
        assert!(unpack(&packed, &sha256).is_err());
    }
}
