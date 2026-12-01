use std::collections::HashMap;

use percent_encoding::percent_decode_str;
use url::Url;

use serde::{Deserialize, Serialize};

use crate::prelude::*;
use crate::strings::escape_html;
use crate::url_encoding::percent_encode_component;
use crate::web_url::is_web_url_on_domains;

#[derive(Deserialize, Serialize)]

pub struct OEmbedResponse {
    pub author_name: String,
    pub author_url: String,
    pub html: String,
    pub provider_name: String,
    pub provider_url: String,
    pub title: String,
    pub version: String,
}

#[derive(Deserialize, Debug)]
pub struct OEmbedRequest {
    pub url: String,
}

// https://github.com/WordPress/wordpress-develop/blob/master/src/wp-includes/class-wp-oembed.php
pub fn url_to_oembed_endpoint(url: String, base_url: Option<String>) -> UtilResult<Url> {
    let parsed_url = Url::parse(url.as_str())?;
    if parsed_url.host_str().is_none() {
        return Err(UtilError::new(
            UtilErrorType::Other,
            "Failed to parse host from URL.".to_string(),
            None,
        ));
    }
    // http is accepted for routing: the URL only goes to the provider, which canonicalises it.
    let on_domains = |domains: &[&str]| is_web_url_on_domains(&parsed_url, domains);
    let encoded_url = percent_encode_component(&url);
    if on_domains(&["youtu.be", "youtube.com"]) {
        return oembed_url_builder(
            "https://www.youtube.com/oembed",
            &format!("url={encoded_url}&format=json&maxwidth=780&maxheight=440"),
        );
    }
    if on_domains(&["twitter.com", "x.com"]) {
        return oembed_url_builder(
            "https://publish.twitter.com/oembed",
            &format!("url={encoded_url}&maxwidth=780&maxheight=440"),
        );
    }
    if on_domains(&["soundcloud.com"]) {
        return oembed_url_builder(
            "https://soundcloud.com/oembed",
            &format!("url={encoded_url}&format=json&maxwidth=780&maxheight=440"),
        );
    }
    if on_domains(&["open.spotify.com", "play.spotify.com"]) {
        return oembed_url_builder(
            "https://embed.spotify.com/oembed",
            &format!("url={encoded_url}&format=json&height=335&width=780"),
        );
    }
    if on_domains(&["flickr.com", "flic.kr"]) {
        return oembed_url_builder(
            "https://www.flickr.com/services/oembed",
            &format!("url={encoded_url}&format=json&maxwidth=780&maxheight=780"),
        );
    }
    if on_domains(&["vimeo.com"]) {
        let base = require_base_url(base_url.as_deref(), "vimeo")?;
        return oembed_url_builder(
            &format!("{}/api/v0/cms/gutenberg/oembed/vimeo", base),
            &format!("url={encoded_url}"),
        );
    }
    if on_domains(&["menti.com", "mentimeter.com"]) {
        let base = require_base_url(base_url.as_deref(), "mentimeter")?;
        return oembed_url_builder(
            &format!("{}/api/v0/cms/gutenberg/oembed/mentimeter", base),
            &format!("url={encoded_url}"),
        );
    }
    if on_domains(&["thinglink.com"]) {
        let base = require_base_url(base_url.as_deref(), "thinglink")?;
        return oembed_url_builder(
            &format!("{}/api/v0/cms/gutenberg/oembed/thinglink", base),
            &format!("url={encoded_url}"),
        );
    }
    if on_domains(&["imgur.com"]) {
        return oembed_url_builder(
            "https://api.imgur.com/oembed",
            &format!("url={encoded_url}&maxwidth=780"),
        );
    }
    if on_domains(&["reddit.com"]) {
        return oembed_url_builder(
            "https://www.reddit.com/oembed",
            &format!("url={encoded_url}&format=json"),
        );
    }
    if on_domains(&["slideshare.net"]) {
        return oembed_url_builder(
            "https://www.slideshare.net/api/oembed/2",
            &format!("url={encoded_url}&format=json"),
        );
    }
    if on_domains(&["ted.com"]) {
        return oembed_url_builder(
            "https://www.ted.com/services/v1/oembed.json",
            &format!("url={encoded_url}"),
        );
    }
    if on_domains(&["tumblr.com"]) {
        // Old tumblr api, v2 is latest, but WP uses 1.0
        return oembed_url_builder(
            "https://www.tumblr.com/oembed/1.0",
            &format!("url={encoded_url}&format=json"),
        );
    }
    Err(UtilError::new(
        UtilErrorType::Other,
        "Link not supported for embedding.".to_string(),
        None,
    ))
}

fn require_base_url<'a>(base_url: Option<&'a str>, provider: &str) -> UtilResult<&'a str> {
    base_url.ok_or_else(|| {
        UtilError::new(
            UtilErrorType::Other,
            format!("base_url is required for {provider} oembed"),
            None,
        )
    })
}

pub fn mentimeter_oembed_response_builder(
    url: String,
    base_url: String,
) -> UtilResult<OEmbedResponse> {
    let mut parsed_url = Url::parse(url.as_str()).map_err(|e| {
        UtilError::new(
            UtilErrorType::UrlParse,
            "Failed to parse url".to_string(),
            Some(e.into()),
        )
    })?;
    ensure_https_on_domains(&mut parsed_url, &["menti.com", "mentimeter.com"])?;
    // Get the height and title params
    let params: HashMap<_, _> = parsed_url.query_pairs().into_owned().collect();
    // We want to remove the query params so that the iframe src url doesn't have them
    parsed_url.set_query(None);
    let decoded_title = percent_decode_str(
        params
            .get("title")
            .unwrap_or(&"Mentimeter%20embed".to_string()),
    )
    .decode_utf8()
    .map_err(|_| {
        UtilError::new(
            UtilErrorType::Other,
            "Failed to decode title parameter as UTF-8 for mentimeter embed".to_string(),
            None,
        )
    })?
    .to_string();

    let response = OEmbedResponse {
        author_name: "Mooc.fi".to_string(),
        author_url: base_url,
        html: iframe_html("", &parsed_url, embed_height(&params), &decoded_title),
        provider_name: "mentimeter".to_string(),
        provider_url: parsed_url
            .host_str()
            .unwrap_or("https://www.mentimeter.com")
            .to_string(),
        title: decoded_title,
        version: "1.0".to_string(),
    };
    Ok(response)
}

pub fn thinglink_oembed_response_builder(
    url: String,
    base_url: String,
) -> UtilResult<OEmbedResponse> {
    let mut parsed_url = Url::parse(url.as_str()).map_err(|e| {
        UtilError::new(
            UtilErrorType::UrlParse,
            "Failed to parse url".to_string(),
            Some(e.into()),
        )
    })?;
    ensure_https_on_domains(&mut parsed_url, &["thinglink.com"])?;
    // Get the height and title params
    let params: HashMap<_, _> = parsed_url.query_pairs().into_owned().collect();
    // We want to remove the query params so that the iframe src url doesn't have them
    parsed_url.set_query(None);
    let decoded_title = percent_decode_str(
        params
            .get("title")
            .unwrap_or(&"Thinlink%20embed".to_string()),
    )
    .decode_utf8()
    .map_err(|_| {
        UtilError::new(
            UtilErrorType::Other,
            "Failed to decode title parameter as UTF-8 for thinglink embed".to_string(),
            None,
        )
    })?
    .to_string();

    let response = OEmbedResponse {
        author_name: "Mooc.fi".to_string(),
        author_url: base_url,
        html: iframe_html(
            r#"sandbox="allow-scripts allow-same-origin" "#,
            &parsed_url,
            embed_height(&params),
            &decoded_title,
        ),
        provider_name: "thinglink".to_string(),
        provider_url: parsed_url
            .host_str()
            .unwrap_or("https://www.thinglink.com/")
            .to_string(),
        title: decoded_title,
        version: "1.0".to_string(),
    };
    Ok(response)
}

pub fn vimeo_oembed_response_builder(url: String, base_url: String) -> UtilResult<OEmbedResponse> {
    let mut parsed_url = Url::parse(url.as_str()).map_err(|e| {
        UtilError::new(
            UtilErrorType::UrlParse,
            "Failed to parse url".to_string(),
            Some(e.into()),
        )
    })?;
    // Get the height and title params
    let params: HashMap<_, _> = parsed_url.query_pairs().into_owned().collect();
    // We want to remove the query params so that the iframe src url doesn't have them
    parsed_url.set_query(None);
    let decoded_title =
        percent_decode_str(params.get("title").unwrap_or(&"Vimeo%20embed".to_string()))
            .decode_utf8()
            .map_err(|_| {
                UtilError::new(
                    UtilErrorType::Other,
                    "Failed to decode title parameter as UTF-8 for vimeo embed".to_string(),
                    None,
                )
            })?
            .to_string();

    let path = parsed_url.path();
    let video_id = extract_numerical_id(path).ok_or_else(|| {
        UtilError::new(
            UtilErrorType::Other,
            "Could not find video id from url".to_string(),
            None,
        )
    })?;

    let mut iframe_url = Url::parse("https://player.vimeo.com").map_err(|e| {
        UtilError::new(
            UtilErrorType::UrlParse,
            "Failed to parse url".to_string(),
            Some(e.into()),
        )
    })?;
    iframe_url.set_path(&format!("/video/{}", video_id));
    iframe_url.set_query(Some("app_id=122963"));

    let response = OEmbedResponse {
        author_name: "Mooc.fi".to_string(),
        author_url: base_url,
        html: iframe_html(
            r#"sandbox="allow-scripts allow-same-origin" frameborder="0" "#,
            &iframe_url,
            embed_height(&params),
            &decoded_title,
        ),
        provider_name: "vimeo".to_string(),
        provider_url: parsed_url
            .host_str()
            .unwrap_or("https://www.vimeo.com/")
            .to_string(),
        title: decoded_title,
        version: "1.0".to_string(),
    };
    Ok(response)
}

/// Builds the embed iframe. `extra_attributes` is trusted markup; `src` and `title` are escaped.
fn iframe_html(extra_attributes: &str, src: &Url, height: u32, title: &str) -> String {
    format!(
        r#"<iframe {extra_attributes}src="{}" style="width: 99%;" height="{height}" title="{}"></iframe>"#,
        escape_html(src.as_str()),
        escape_html(title),
    )
}

/// The `height` query parameter in pixels (`800` or `800px`), clamped to 100–2000; 500 when missing
/// or not a number.
fn embed_height(params: &HashMap<String, String>) -> u32 {
    params
        .get("height")
        .and_then(|height| {
            height
                .trim()
                .trim_end_matches("px")
                .trim_end()
                .parse::<u32>()
                .ok()
        })
        .map(|height| height.clamp(100, 2000))
        .unwrap_or(500)
}

/// Rejects a URL off `domains` and upgrades an http one, so the iframe never loads mixed content.
fn ensure_https_on_domains(url: &mut Url, domains: &[&str]) -> UtilResult<()> {
    if is_web_url_on_domains(url, domains) && url.set_scheme("https").is_ok() {
        Ok(())
    } else {
        Err(UtilError::new(
            UtilErrorType::Other,
            "Link not supported for embedding.".to_string(),
            None,
        ))
    }
}

fn oembed_url_builder(url: &str, query_params: &str) -> UtilResult<Url> {
    let mut endpoint_url = Url::parse(url)?;
    endpoint_url.set_query(Some(query_params));
    Ok(endpoint_url)
}

fn extract_numerical_id(path: &str) -> Option<String> {
    path.split('/')
        .map(|o| o.trim())
        .find(|segment| !segment.is_empty() && segment.chars().all(|c| c.is_ascii_digit()))
        .map(|s| s.to_string())
}

#[cfg(test)]
mod tests {
    use url::Url;

    use super::*;
    #[test]
    fn works_with_youtu_be() {
        assert_eq!(
            url_to_oembed_endpoint("https://youtu.be/dQw4w9WgXcQ".to_string(), None).unwrap(),
            Url::parse(
                "https://www.youtube.com/oembed?url=https%3A%2F%2Fyoutu%2Ebe%2FdQw4w9WgXcQ&format=json&maxwidth=780&maxheight=440"
            )
            .unwrap()
        )
    }
    #[test]
    fn works_with_youtube_com() {
        assert_eq!(
            url_to_oembed_endpoint("https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string(), None)
                .unwrap(),
            Url::parse("https://www.youtube.com/oembed?url=https%3A%2F%2Fwww%2Eyoutube%2Ecom%2Fwatch%3Fv%3DdQw4w9WgXcQ&format=json&maxwidth=780&maxheight=440").unwrap()
        )
    }
    #[test]
    fn works_with_youtube_com_playlist() {
        assert_eq!(
            url_to_oembed_endpoint(
                "https://www.youtube.com/playlist?list=gYLqDMMh1GEbHf-Q1".to_string(), None
            )
            .unwrap(),
            Url::parse("https://www.youtube.com/oembed?url=https%3A%2F%2Fwww%2Eyoutube%2Ecom%2Fplaylist%3Flist%3DgYLqDMMh1GEbHf%2DQ1&format=json&maxwidth=780&maxheight=440").unwrap()
        )
    }
    #[test]
    fn works_with_open_spotify_com() {
        assert_eq!(url_to_oembed_endpoint(
            "http://open.spotify.com/track/298gs9ATwKlQR".to_string(), None
        )
        .unwrap(),
        Url::parse("https://embed.spotify.com/oembed?url=http%3A%2F%2Fopen%2Espotify%2Ecom%2Ftrack%2F298gs9ATwKlQR&format=json&height=335&width=780").unwrap())
    }
    #[test]
    fn works_with_flic_kr_com() {
        assert_eq!(
            url_to_oembed_endpoint("https://flic.kr/p/2jJ".to_string(), None).unwrap(),
            Url::parse(
                "https://www.flickr.com/services/oembed?url=https%3A%2F%2Fflic%2Ekr%2Fp%2F2jJ&format=json&maxwidth=780&maxheight=780"
            ).unwrap()
        )
    }

    #[test]
    fn works_with_thinglink() {
        assert_eq!(
            url_to_oembed_endpoint(
                "https://www.thinglink.com/card/1205257932048957445".to_string(),
                Some("http://project-331.local".to_string())
            )
            .unwrap()
            .to_string(),
            "http://project-331.local/api/v0/cms/gutenberg/oembed/thinglink?url=https%3A%2F%2Fwww%2Ethinglink%2Ecom%2Fcard%2F1205257932048957445"
        )
    }

    #[test]
    fn works_with_vimeo() {
        assert_eq!(
            url_to_oembed_endpoint(
                "https://vimeo.com/275255674".to_string(),
                Some("http://project-331.local".to_string())
            )
            .unwrap()
            .to_string(),
            "http://project-331.local/api/v0/cms/gutenberg/oembed/vimeo?url=https%3A%2F%2Fvimeo%2Ecom%2F275255674"
        )
    }
}
