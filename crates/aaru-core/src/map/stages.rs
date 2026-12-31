//! The names and covers of the Miliastra Wonderland's stages: the game only sends their numbers.

use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::json;

use crate::account::Realm;
use crate::lang::Lang;
use crate::online::web;

/// What the page of a stage on HoYoLAB asks, without signing in.
const DETAILS: &str =
    "https://bbs-api-os.hoyolab.com/community/ugc_community/web/api/level/full/info";

const MAX_CHARS: usize = 60;

const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// Discord refuses longer addresses.
const MAX_ADDRESS: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage {
    pub name: String,
    cover: Option<String>,
}

impl Stage {
    /// The address of its cover, square, for Discord. It stops working after about a day.
    pub fn square(&self) -> Option<String> {
        let address = self.sized("m_fill,w_512,h_512")?;
        (address.len() <= MAX_ADDRESS).then_some(address)
    }

    pub fn download_cover(&self) -> Result<Option<Vec<u8>>> {
        let address = self.sized("w_640");
        address
            .map(|address| web::download_up_to(&address, MAX_BYTES))
            .transpose()
    }

    /// The site makes a smaller one of the original, 2 MB.
    fn sized(&self, how: &str) -> Option<String> {
        let cover = self.cover.as_ref()?;
        Some(format!("{cover}&x-oss-process=image/resize,{how}"))
    }
}

/// `None` for the realm whose stages are on another site.
fn region(realm: Realm) -> Option<&'static str> {
    match realm {
        Realm::America => Some("os_usa"),
        Realm::Europe => Some("os_euro"),
        Realm::Asia => Some("os_asia"),
        Realm::TwHkMo => Some("os_cht"),
        Realm::China => None,
    }
}

/// `None` if the site does not know this stage, such as one being tested by its author.
pub fn ask(id: u64, realm: Realm, lang: Lang) -> Result<Option<Stage>> {
    let Some(region) = region(realm) else {
        return Ok(None);
    };
    let question = json!({
        "region": region,
        "level_id": id.to_string(),
        "agg_req_list": [{ "api_name": "level_detail" }],
    });
    let lang = match lang {
        Lang::English => "en-us",
        Lang::French => "fr-fr",
    };
    parse(&web::ask_in(DETAILS, &question, lang)?)
}

fn parse(answer: &[u8]) -> Result<Option<Stage>> {
    #[derive(Deserialize)]
    struct Answer {
        retcode: i64,
        data: Option<Data>,
    }
    #[derive(Deserialize)]
    struct Data {
        resp_map: Parts,
    }
    #[derive(Deserialize)]
    struct Parts {
        level_detail: Part,
    }
    #[derive(Deserialize)]
    struct Part {
        data: Option<Detail>,
    }
    #[derive(Deserialize)]
    struct Detail {
        level_detail_response: Option<Response>,
    }
    #[derive(Deserialize)]
    struct Response {
        level_info: Option<Info>,
    }
    #[derive(Deserialize)]
    struct Info {
        level_name: String,
        #[serde(default)]
        cover_img: Option<Cover>,
    }
    #[derive(Deserialize)]
    struct Cover {
        url: String,
    }

    let answer: Answer = serde_json::from_slice(answer)?;
    ensure!(answer.retcode == 0, "HoYoLAB answered {}", answer.retcode);
    let info = answer
        .data
        .and_then(|data| data.resp_map.level_detail.data)
        .and_then(|detail| detail.level_detail_response)
        .and_then(|response| response.level_info);
    Ok(info.and_then(|info| {
        // Written by a player.
        let name = info.level_name.chars().filter(|c| !c.is_control());
        let name: String = name.take(MAX_CHARS).collect();
        let name = name.trim().to_owned();
        let cover = info.cover_img.map(|cover| cover.url);
        (!name.is_empty()).then(|| Stage {
            name,
            cover: cover.filter(|address| is_cover(address)),
        })
    }))
}

/// Its key is already in the address: a parameter can be added.
fn is_cover(address: &str) -> bool {
    let site = address
        .strip_prefix("https://")
        .and_then(|rest| rest.split_once('/'));
    site.is_some_and(|(site, path)| site.ends_with(".hoyoverse.com") && path.contains('?'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_name_and_the_cover_of_a_stage() {
        let answer = |detail: serde_json::Value| {
            let answer =
                json!({ "retcode": 0, "data": { "resp_map": { "level_detail": detail } } });
            parse(answer.to_string().as_bytes())
        };
        let stage = |name: &str, cover: &str| {
            answer(
                json!({ "retcode": 0, "data": { "level_detail_response": { "level_info": {
                "level_id": "7777129670", "level_name": name, "cover_img": { "url": cover },
            } } } }),
            )
            .unwrap()
        };
        let found = stage(" Day\ndream ", "https://a.hoyoverse.com/a.png?auth_key=1").unwrap();
        assert_eq!(found.name, "Daydream");
        let square = "https://a.hoyoverse.com/a.png?auth_key=1&x-oss-process=image/resize,m_fill,w_512,h_512";
        assert_eq!(found.square().unwrap(), square);
        for other in [
            "",
            "http://a.hoyoverse.com/a.png?a",
            "https://hoyoverse.com.example.org/a.png?a",
            "https://example.org/.hoyoverse.com/a.png?a",
        ] {
            assert_eq!(stage("Daydream", other).unwrap().square(), None);
        }
        assert_eq!(stage("", ""), None);
        let unknown = json!({ "retcode": -2_000_431, "message": "", "data": null });
        assert_eq!(answer(unknown).unwrap(), None);
        assert!(parse(br#"{"retcode":-1,"data":null}"#).is_err());
    }

    #[test]
    #[ignore = "asks HoYoLAB"]
    fn asks_the_site() {
        let stage = ask(29_090_551_272, Realm::Europe, Lang::English).unwrap();
        let stage = stage.unwrap();
        assert_eq!(stage.name, "DPS Dummy Calculator");
        assert!(stage.square().is_some());
        assert!(stage.download_cover().unwrap().unwrap().len() > 10_000);
        assert_eq!(ask(1, Realm::Europe, Lang::English).unwrap(), None);
    }
}
