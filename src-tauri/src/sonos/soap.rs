use crate::sonos::models::{PlaybackStatus, SonosFavoriteItem, SonosZoneGroup, SonosZoneMember};
use futures::future::join_all;
use reqwest::Client;
use std::time::Duration;
use url::Url;

pub const AV_TRANSPORT_ENDPOINT: &str = "/MediaRenderer/AVTransport/Control";
pub const AV_TRANSPORT_SERVICE: &str = "urn:schemas-upnp-org:service:AVTransport:1";

pub const RENDERING_CONTROL_ENDPOINT: &str = "/MediaRenderer/RenderingControl/Control";
pub const RENDERING_CONTROL_SERVICE: &str = "urn:schemas-upnp-org:service:RenderingControl:1";

pub const CONTENT_DIRECTORY_ENDPOINT: &str = "/MediaServer/ContentDirectory/Control";
pub const CONTENT_DIRECTORY_SERVICE: &str = "urn:schemas-upnp-org:service:ContentDirectory:1";

pub const ZONE_GROUP_TOPOLOGY_ENDPOINT: &str = "/ZoneGroupTopology/Control";
pub const ZONE_GROUP_TOPOLOGY_SERVICE: &str = "urn:schemas-upnp-org:service:ZoneGroupTopology:1";

/// Escape special XML characters so values or inner DIDL-Lite XML can be embedded inside SOAP tags.
pub fn xml_escape(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len() + 16);
    for ch in input.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

/// Build a standard UPnP SOAP XML envelope for the given service, action, and inner arguments XML.
pub fn build_soap_envelope(service: &str, action: &str, args_xml: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/">
  <s:Body>
    <u:{action} xmlns:u="{service}">
      {args_xml}
    </u:{action}>
  </s:Body>
</s:Envelope>"#
    )
}

/// Send an HTTP POST SOAP request to a Sonos speaker on port 1400.
pub async fn send_soap_request(
    ip: &str,
    endpoint: &str,
    service: &str,
    action: &str,
    args_xml: &str,
) -> Result<String, String> {
    let url = format!("http://{ip}:1400{endpoint}");
    let soap_action_header = format!("\"{service}#{action}\"");
    let body = build_soap_envelope(service, action, args_xml);

    let client = Client::builder()
        .timeout(Duration::from_millis(3000))
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

    let response = client
        .post(&url)
        .header("Content-Type", "text/xml; charset=\"utf-8\"")
        .header("SOAPACTION", soap_action_header)
        .body(body)
        .send()
        .await
        .map_err(|e| format!("SOAP request {action} to {ip} failed: {e}"))?;

    let status = response.status();
    let response_text = response
        .text()
        .await
        .map_err(|e| format!("Failed to read SOAP response from {ip}: {e}"))?;

    if !status.is_success() {
        return Err(format!(
            "Sonos SOAP {action} returned HTTP {status}: {response_text}"
        ));
    }

    Ok(response_text)
}

/// Find the text content of the first element matching `tag_name` (case-insensitive local name).
fn find_xml_tag_text(doc: &roxmltree::Document, tag_name: &str) -> Option<String> {
    doc.descendants()
        .find(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case(tag_name))
        .and_then(|n| n.text())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Resolve a potentially relative Sonos albumArtURI against `http://{ip}:1400`.
fn resolve_sonos_art_uri(raw_uri: &str, ip: &str) -> String {
    if raw_uri.starts_with("http://") || raw_uri.starts_with("https://") {
        raw_uri.to_string()
    } else if raw_uri.starts_with('/') {
        format!("http://{ip}:1400{raw_uri}")
    } else {
        format!("http://{ip}:1400/{raw_uri}")
    }
}

/// Parse DIDL-Lite XML inside `TrackMetaData` to extract title, artist, album, and albumArtURI.
pub fn parse_didl_metadata(
    didl_xml: &str,
    ip: &str,
) -> (Option<String>, Option<String>, Option<String>, Option<String>) {
    let trimmed = didl_xml.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("NOT_IMPLEMENTED") {
        return (None, None, None, None);
    }

    let Ok(doc) = roxmltree::Document::parse(trimmed) else {
        return (None, None, None, None);
    };

    let title = find_xml_tag_text(&doc, "title")
        .or_else(|| find_xml_tag_text(&doc, "streamContent"));
    let artist = find_xml_tag_text(&doc, "creator")
        .or_else(|| find_xml_tag_text(&doc, "albumArtist"));
    let album = find_xml_tag_text(&doc, "album");

    let album_art_uri =
        find_xml_tag_text(&doc, "albumArtURI").map(|raw_uri| resolve_sonos_art_uri(&raw_uri, ip));

    (title, artist, album, album_art_uri)
}

/// Parse `GetPositionInfo` SOAP response XML.
pub fn parse_position_info_xml(xml: &str, ip: &str) -> Result<PlaybackStatus, String> {
    let doc = roxmltree::Document::parse(xml)
        .map_err(|e| format!("Invalid GetPositionInfo XML: {e}"))?;

    let track_uri = find_xml_tag_text(&doc, "TrackURI").unwrap_or_default();
    let duration = find_xml_tag_text(&doc, "TrackDuration").unwrap_or_else(|| "0:00:00".to_string());
    let rel_time = find_xml_tag_text(&doc, "RelTime").unwrap_or_else(|| "0:00:00".to_string());
    let track_metadata = find_xml_tag_text(&doc, "TrackMetaData").unwrap_or_default();

    let (meta_title, meta_artist, meta_album, album_art_uri) =
        parse_didl_metadata(&track_metadata, ip);

    let fallback_title = if !track_uri.is_empty() {
        track_uri
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("Unknown Track")
            .to_string()
    } else {
        "No Track Selected".to_string()
    };

    Ok(PlaybackStatus {
        ip: ip.to_string(),
        transport_state: "STOPPED".to_string(),
        is_playing: false,
        title: meta_title.unwrap_or(fallback_title),
        artist: meta_artist.unwrap_or_else(|| "Unknown Artist".to_string()),
        album: meta_album.unwrap_or_default(),
        album_art_uri,
        track_uri,
        duration,
        rel_time,
        volume: 0,
    })
}

/// Parse `GetTransportInfo` SOAP response XML to extract `CurrentTransportState`.
pub fn parse_transport_state_xml(xml: &str) -> Option<String> {
    let doc = roxmltree::Document::parse(xml).ok()?;
    find_xml_tag_text(&doc, "CurrentTransportState")
}

/// Parse `GetVolume` SOAP response XML to extract `CurrentVolume`.
pub fn parse_volume_xml(xml: &str) -> Option<u16> {
    let doc = roxmltree::Document::parse(xml).ok()?;
    find_xml_tag_text(&doc, "CurrentVolume")?
        .parse::<u16>()
        .ok()
        .map(|v| v.min(100))
}

/// Parse `ContentDirectory:1#Browse` response XML for `FV:2` (Sonos Favorites).
pub fn parse_favorites_browse_xml(
    soap_xml: &str,
    speaker_ip: &str,
) -> Result<Vec<SonosFavoriteItem>, String> {
    let outer_doc = roxmltree::Document::parse(soap_xml)
        .map_err(|e| format!("Invalid ContentDirectory Browse XML: {e}"))?;

    let Some(didl_str) = find_xml_tag_text(&outer_doc, "Result") else {
        return Ok(Vec::new());
    };

    let didl_doc = roxmltree::Document::parse(&didl_str)
        .map_err(|e| format!("Invalid Favorites DIDL-Lite XML: {e}"))?;

    let mut favorites = Vec::new();

    for node in didl_doc.descendants().filter(|n| {
        n.is_element()
            && (n.tag_name().name().eq_ignore_ascii_case("item")
                || n.tag_name().name().eq_ignore_ascii_case("container"))
    }) {
        let get_child = |tag: &str| -> Option<String> {
            node.children()
                .find(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case(tag))
                .and_then(|c| c.text())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };

        let Some(uri) = get_child("res") else {
            continue;
        };

        let id = node
            .attribute("id")
            .unwrap_or("FV:2/item")
            .trim()
            .to_string();
        let title = get_child("title").unwrap_or_else(|| "Untitled Favorite".to_string());
        let description = get_child("description")
            .or_else(|| get_child("creator"))
            .or_else(|| get_child("type"))
            .unwrap_or_default();
        let album_art_uri =
            get_child("albumArtURI").map(|raw| resolve_sonos_art_uri(&raw, speaker_ip));

        // Sonos stores the target item's DIDL-Lite metadata inside <r:resMD>
        let metadata = get_child("resMD").unwrap_or_default();

        favorites.push(SonosFavoriteItem {
            id,
            title,
            description,
            album_art_uri,
            uri,
            metadata,
        });
    }

    Ok(favorites)
}

// High-level SOAP actions

pub async fn av_play(ip: &str) -> Result<(), String> {
    send_soap_request(
        ip,
        AV_TRANSPORT_ENDPOINT,
        AV_TRANSPORT_SERVICE,
        "Play",
        "<InstanceID>0</InstanceID><Speed>1</Speed>",
    )
    .await
    .map(|_| ())
}

pub async fn av_pause(ip: &str) -> Result<(), String> {
    send_soap_request(
        ip,
        AV_TRANSPORT_ENDPOINT,
        AV_TRANSPORT_SERVICE,
        "Pause",
        "<InstanceID>0</InstanceID>",
    )
    .await
    .map(|_| ())
}

pub async fn av_next(ip: &str) -> Result<(), String> {
    send_soap_request(
        ip,
        AV_TRANSPORT_ENDPOINT,
        AV_TRANSPORT_SERVICE,
        "Next",
        "<InstanceID>0</InstanceID>",
    )
    .await
    .map(|_| ())
}

pub async fn av_previous(ip: &str) -> Result<(), String> {
    send_soap_request(
        ip,
        AV_TRANSPORT_ENDPOINT,
        AV_TRANSPORT_SERVICE,
        "Previous",
        "<InstanceID>0</InstanceID>",
    )
    .await
    .map(|_| ())
}

pub async fn av_seek(ip: &str, target_hms: &str) -> Result<(), String> {
    let escaped_target = xml_escape(target_hms);
    let args = format!(
        "<InstanceID>0</InstanceID><Unit>REL_TIME</Unit><Target>{escaped_target}</Target>"
    );
    send_soap_request(
        ip,
        AV_TRANSPORT_ENDPOINT,
        AV_TRANSPORT_SERVICE,
        "Seek",
        &args,
    )
    .await
    .map(|_| ())
}

pub async fn av_set_transport_uri(
    ip: &str,
    current_uri: &str,
    current_uri_metadata: &str,
) -> Result<(), String> {
    let escaped_uri = xml_escape(current_uri);
    let escaped_metadata = xml_escape(current_uri_metadata);
    let args = format!(
        "<InstanceID>0</InstanceID><CurrentURI>{escaped_uri}</CurrentURI><CurrentURIMetaData>{escaped_metadata}</CurrentURIMetaData>"
    );

    send_soap_request(
        ip,
        AV_TRANSPORT_ENDPOINT,
        AV_TRANSPORT_SERVICE,
        "SetAVTransportURI",
        &args,
    )
    .await
    .map(|_| ())
}

/// Queue the next URI on Sonos (`SetNextAVTransportURI`) so the speaker pre-buffers and transitions
/// seamlessly when the current track finishes.
pub async fn av_set_next_transport_uri(
    ip: &str,
    next_uri: &str,
    next_uri_metadata: &str,
) -> Result<(), String> {
    let escaped_uri = xml_escape(next_uri);
    let escaped_metadata = xml_escape(next_uri_metadata);
    let args = format!(
        "<InstanceID>0</InstanceID><NextURI>{escaped_uri}</NextURI><NextURIMetaData>{escaped_metadata}</NextURIMetaData>"
    );

    send_soap_request(
        ip,
        AV_TRANSPORT_ENDPOINT,
        AV_TRANSPORT_SERVICE,
        "SetNextAVTransportURI",
        &args,
    )
    .await
    .map(|_| ())
}

/// Ensure a speaker is a standalone group coordinator if it was previously slaved to another room.
pub async fn av_become_standalone_coordinator(ip: &str) -> Result<(), String> {
    send_soap_request(
        ip,
        AV_TRANSPORT_ENDPOINT,
        AV_TRANSPORT_SERVICE,
        "BecomeCoordinatorOfStandaloneGroup",
        "<InstanceID>0</InstanceID>",
    )
    .await
    .map(|_| ())
}

/// Query Sonos Favorites (`ObjectID = FV:2`) from `/MediaServer/ContentDirectory/Control`.
pub async fn browse_favorites(speaker_ip: &str) -> Result<Vec<SonosFavoriteItem>, String> {
    let args = concat!(
        "<ObjectID>FV:2</ObjectID>",
        "<BrowseFlag>BrowseDirectChildren</BrowseFlag>",
        "<Filter>*</Filter>",
        "<StartingIndex>0</StartingIndex>",
        "<RequestedCount>100</RequestedCount>",
        "<SortCriteria></SortCriteria>"
    );

    let xml = send_soap_request(
        speaker_ip,
        CONTENT_DIRECTORY_ENDPOINT,
        CONTENT_DIRECTORY_SERVICE,
        "Browse",
        args,
    )
    .await?;

    parse_favorites_browse_xml(&xml, speaker_ip)
}

/// Play a Sonos Favorite item by calling `SetAVTransportURI` followed by `Play`.
/// Includes automatic fallback if the speaker is grouped or rejects favorite metadata (UPnP 701).
pub async fn play_favorite(speaker_ip: &str, favorite: SonosFavoriteItem) -> Result<(), String> {
    if av_set_transport_uri(speaker_ip, &favorite.uri, &favorite.metadata)
        .await
        .is_ok()
    {
        if av_play(speaker_ip).await.is_ok() {
            return Ok(());
        }
    }

    // Fallback for UPnP 701: unjoin speaker from any slave group and retry
    let _ = av_become_standalone_coordinator(speaker_ip).await;
    if av_set_transport_uri(speaker_ip, &favorite.uri, &favorite.metadata)
        .await
        .is_err()
    {
        av_set_transport_uri(speaker_ip, &favorite.uri, "").await?;
    }
    av_play(speaker_ip).await
}

pub async fn rc_get_volume(ip: &str) -> Result<u16, String> {
    let xml = send_soap_request(
        ip,
        RENDERING_CONTROL_ENDPOINT,
        RENDERING_CONTROL_SERVICE,
        "GetVolume",
        "<InstanceID>0</InstanceID><Channel>Master</Channel>",
    )
    .await?;

    parse_volume_xml(&xml).ok_or_else(|| "Failed to parse CurrentVolume from SOAP response".to_string())
}

pub async fn rc_set_volume(ip: &str, volume: u16) -> Result<(), String> {
    let clamped = volume.min(100);
    let args = format!(
        "<InstanceID>0</InstanceID><Channel>Master</Channel><DesiredVolume>{clamped}</DesiredVolume>"
    );
    send_soap_request(
        ip,
        RENDERING_CONTROL_ENDPOINT,
        RENDERING_CONTROL_SERVICE,
        "SetVolume",
        &args,
    )
    .await
    .map(|_| ())
}

/// Fetch combined playback status (`GetPositionInfo`, `GetTransportInfo`, and `GetVolume`) concurrently.
pub async fn fetch_playback_status(ip: &str) -> Result<PlaybackStatus, String> {
    let pos_fut = send_soap_request(
        ip,
        AV_TRANSPORT_ENDPOINT,
        AV_TRANSPORT_SERVICE,
        "GetPositionInfo",
        "<InstanceID>0</InstanceID>",
    );
    let transport_fut = send_soap_request(
        ip,
        AV_TRANSPORT_ENDPOINT,
        AV_TRANSPORT_SERVICE,
        "GetTransportInfo",
        "<InstanceID>0</InstanceID>",
    );
    let vol_fut = rc_get_volume(ip);

    let (pos_res, transport_res, vol_res) = tokio::join!(pos_fut, transport_fut, vol_fut);

    let pos_xml = pos_res?;
    let mut status = parse_position_info_xml(&pos_xml, ip)?;

    if let Ok(transport_xml) = transport_res {
        if let Some(state) = parse_transport_state_xml(&transport_xml) {
            status.is_playing = state.eq_ignore_ascii_case("PLAYING")
                || state.eq_ignore_ascii_case("TRANSITIONING");
            status.transport_state = state;
        }
    }

    if let Ok(volume) = vol_res {
        status.volume = volume;
    }

    Ok(status)
}

/// Parse `ZoneGroupTopology:1#GetZoneGroupState` SOAP XML into structured Sonos speaker groups.
pub fn parse_zone_group_state_xml(soap_xml: &str) -> Result<Vec<SonosZoneGroup>, String> {
    let outer_doc = roxmltree::Document::parse(soap_xml)
        .map_err(|e| format!("Invalid ZoneGroupTopology SOAP XML: {e}"))?;

    let Some(state_xml) = find_xml_tag_text(&outer_doc, "ZoneGroupState") else {
        return Ok(Vec::new());
    };

    let state_doc = roxmltree::Document::parse(&state_xml)
        .map_err(|e| format!("Invalid inner ZoneGroupState XML: {e}"))?;

    let mut groups = Vec::new();

    for group_node in state_doc
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case("ZoneGroup"))
    {
        let coordinator_uuid = group_node
            .attribute("Coordinator")
            .unwrap_or("")
            .trim()
            .to_string();

        let mut members = Vec::new();
        for member_node in group_node.children().filter(|n| {
            n.is_element() && n.tag_name().name().eq_ignore_ascii_case("ZoneGroupMember")
        }) {
            // Skip bonded invisible subwoofers / surrounds
            if member_node.attribute("Invisible") == Some("1") {
                continue;
            }
            let uuid = member_node
                .attribute("UUID")
                .unwrap_or("")
                .trim()
                .to_string();
            let location = member_node.attribute("Location").unwrap_or("");
            let ip = Url::parse(location)
                .ok()
                .and_then(|u| u.host_str().map(str::to_string))
                .unwrap_or_default();
            if uuid.is_empty() || ip.is_empty() {
                continue;
            }
            let room_name = member_node
                .attribute("ZoneName")
                .unwrap_or("Sonos Room")
                .trim()
                .to_string();

            let is_coordinator = uuid == coordinator_uuid;
            members.push(SonosZoneMember {
                uuid,
                ip,
                room_name,
                is_coordinator,
                volume: 0,
            });
        }

        if members.is_empty() {
            continue;
        }

        // Put coordinator first for deterministic UI ordering
        members.sort_by(|a, b| {
            b.is_coordinator
                .cmp(&a.is_coordinator)
                .then_with(|| a.room_name.cmp(&b.room_name))
        });

        let coord = members
            .iter()
            .find(|m| m.is_coordinator)
            .unwrap_or(&members[0]);

        groups.push(SonosZoneGroup {
            coordinator_uuid: coord.uuid.clone(),
            coordinator_ip: coord.ip.clone(),
            coordinator_name: coord.room_name.clone(),
            members,
        });
    }

    groups.sort_by(|a, b| a.coordinator_name.cmp(&b.coordinator_name));
    Ok(groups)
}

/// Fetch all Sonos multi-room groups and populate each speaker's live volume concurrently.
pub async fn get_zone_groups_with_volumes(any_speaker_ip: &str) -> Result<Vec<SonosZoneGroup>, String> {
    let xml = send_soap_request(
        any_speaker_ip,
        ZONE_GROUP_TOPOLOGY_ENDPOINT,
        ZONE_GROUP_TOPOLOGY_SERVICE,
        "GetZoneGroupState",
        "",
    )
    .await?;

    let mut groups = parse_zone_group_state_xml(&xml)?;

    // Gather all unique member IPs and query their volume in parallel
    let ips: Vec<String> = groups
        .iter()
        .flat_map(|g| g.members.iter().map(|m| m.ip.clone()))
        .collect();

    let vol_futures = ips.iter().map(|ip| {
        let ip_owned = ip.clone();
        async move {
            let vol = send_soap_request(
                &ip_owned,
                RENDERING_CONTROL_ENDPOINT,
                RENDERING_CONTROL_SERVICE,
                "GetVolume",
                "<InstanceID>0</InstanceID><Channel>Master</Channel>",
            )
            .await
            .ok()
            .and_then(|resp| parse_volume_xml(&resp))
            .unwrap_or(0);
            (ip_owned, vol)
        }
    });

    let vol_map: std::collections::HashMap<String, u16> =
        join_all(vol_futures).await.into_iter().collect();

    for group in &mut groups {
        for member in &mut group.members {
            if let Some(&v) = vol_map.get(&member.ip) {
                member.volume = v;
            }
        }
    }

    Ok(groups)
}

/// Join `member_ip` into the Sonos group led by `coordinator_uuid` (`x-rincon:<UUID>`).
pub async fn av_join_group(member_ip: &str, coordinator_uuid: &str) -> Result<(), String> {
    let clean_uuid = coordinator_uuid
        .trim()
        .trim_start_matches("uuid:")
        .to_string();
    if clean_uuid.is_empty() {
        return Err("Missing coordinator UUID".to_string());
    }
    let rincon_uri = format!("x-rincon:{clean_uuid}");
    av_set_transport_uri(member_ip, &rincon_uri, "").await
}

/// Remove `member_ip` from its current Sonos group so it becomes a standalone speaker.
pub async fn av_leave_group(member_ip: &str) -> Result<(), String> {
    av_become_standalone_coordinator(member_ip).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_position_info_and_didl() {
        let soap_response = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/">
            <s:Body>
                <u:GetPositionInfoResponse xmlns:u="urn:schemas-upnp-org:service:AVTransport:1">
                    <Track>1</Track>
                    <TrackDuration>0:04:12</TrackDuration>
                    <TrackMetaData>&lt;DIDL-Lite xmlns:dc=&quot;http://purl.org/dc/elements/1.1/&quot; xmlns:upnp=&quot;urn:schemas-upnp-org:metadata-1-0/upnp/&quot; xmlns=&quot;urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/&quot;&gt;&lt;item id=&quot;-1&quot; parentID=&quot;-1&quot; restricted=&quot;true&quot;&gt;&lt;dc:title&gt;Everything In Its Right Place&lt;/dc:title&gt;&lt;dc:creator&gt;Radiohead&lt;/dc:creator&gt;&lt;upnp:album&gt;Kid A&lt;/upnp:album&gt;&lt;upnp:albumArtURI&gt;/getaa?s=1&amp;amp;u=x-sonos-spotify%3aspotify%253atrack%253a123&lt;/upnp:albumArtURI&gt;&lt;/item&gt;&lt;/DIDL-Lite&gt;</TrackMetaData>
                    <TrackURI>x-sonos-spotify:spotify%3atrack%3a123</TrackURI>
                    <RelTime>0:01:35</RelTime>
                </u:GetPositionInfoResponse>
            </s:Body>
        </s:Envelope>"#;

        let parsed = parse_position_info_xml(soap_response, "192.168.1.50").unwrap();
        assert_eq!(parsed.title, "Everything In Its Right Place");
        assert_eq!(parsed.artist, "Radiohead");
        assert_eq!(parsed.album, "Kid A");
        assert_eq!(parsed.duration, "0:04:12");
        assert_eq!(parsed.rel_time, "0:01:35");
        assert_eq!(
            parsed.album_art_uri,
            Some("http://192.168.1.50:1400/getaa?s=1&u=x-sonos-spotify%3aspotify%253atrack%253a123".to_string())
        );
    }

    #[test]
    fn test_parse_volume_xml() {
        let xml = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/">
            <s:Body>
                <u:GetVolumeResponse xmlns:u="urn:schemas-upnp-org:service:RenderingControl:1">
                    <CurrentVolume>42</CurrentVolume>
                </u:GetVolumeResponse>
            </s:Body>
        </s:Envelope>"#;
        assert_eq!(parse_volume_xml(xml), Some(42));
    }

    #[test]
    fn test_parse_favorites_browse_xml() {
        let xml = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/">
            <s:Body>
                <u:BrowseResponse xmlns:u="urn:schemas-upnp-org:service:ContentDirectory:1">
                    <Result>&lt;DIDL-Lite xmlns:dc=&quot;http://purl.org/dc/elements/1.1/&quot; xmlns:upnp=&quot;urn:schemas-upnp-org:metadata-1-0/upnp/&quot; xmlns:r=&quot;urn:schemas-rinconnetworks-com:metadata-1-0/&quot; xmlns=&quot;urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/&quot;&gt;&lt;item id=&quot;FV:2/1&quot; parentID=&quot;FV:2&quot; restricted=&quot;true&quot;&gt;&lt;dc:title&gt;Late Night Jazz&lt;/dc:title&gt;&lt;upnp:class&gt;object.itemobject.item.sonos-favorite&lt;/upnp:class&gt;&lt;r:description&gt;YouTube Music Playlist&lt;/r:description&gt;&lt;upnp:albumArtURI&gt;/getaa?s=1&amp;amp;u=x-rincon-cpcontainer%3a1006206cplaylist&lt;/upnp:albumArtURI&gt;&lt;res protocolInfo=&quot;x-rincon-cpcontainer:*:*:*&quot;&gt;x-rincon-cpcontainer:1006206cplaylist&lt;/res&gt;&lt;r:resMD&gt;&amp;lt;DIDL-Lite&amp;gt;&amp;lt;/DIDL-Lite&amp;gt;&lt;/r:resMD&gt;&lt;/item&gt;&lt;/DIDL-Lite&gt;</Result>
                    <NumberReturned>1</NumberReturned>
                    <TotalMatches>1</TotalMatches>
                    <UpdateID>1</UpdateID>
                </u:BrowseResponse>
            </s:Body>
        </s:Envelope>"#;

        let items = parse_favorites_browse_xml(xml, "192.168.1.50").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "FV:2/1");
        assert_eq!(items[0].title, "Late Night Jazz");
        assert_eq!(items[0].description, "YouTube Music Playlist");
        assert_eq!(items[0].uri, "x-rincon-cpcontainer:1006206cplaylist");
        assert_eq!(items[0].metadata, "<DIDL-Lite></DIDL-Lite>");
        assert_eq!(
            items[0].album_art_uri,
            Some("http://192.168.1.50:1400/getaa?s=1&u=x-rincon-cpcontainer%3a1006206cplaylist".to_string())
        );
    }

    #[test]
    fn test_parse_zone_group_state_xml() {
        let soap = r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/">
            <s:Body>
                <u:GetZoneGroupStateResponse xmlns:u="urn:schemas-upnp-org:service:ZoneGroupTopology:1">
                    <ZoneGroupState>&lt;ZoneGroupState&gt;&lt;ZoneGroups&gt;&lt;ZoneGroup Coordinator=&quot;RINCON_AAA&quot; ID=&quot;RINCON_AAA:1&quot;&gt;&lt;ZoneGroupMember UUID=&quot;RINCON_AAA&quot; Location=&quot;http://192.168.1.10:1400/xml/device_description.xml&quot; ZoneName=&quot;Living Room&quot;/&gt;&lt;ZoneGroupMember UUID=&quot;RINCON_BBB&quot; Location=&quot;http://192.168.1.11:1400/xml/device_description.xml&quot; ZoneName=&quot;Kitchen&quot;/&gt;&lt;ZoneGroupMember UUID=&quot;RINCON_SUB&quot; Location=&quot;http://192.168.1.12:1400/xml/device_description.xml&quot; ZoneName=&quot;Living Room&quot; Invisible=&quot;1&quot;/&gt;&lt;/ZoneGroup&gt;&lt;/ZoneGroups&gt;&lt;/ZoneGroupState&gt;</ZoneGroupState>
                </u:GetZoneGroupStateResponse>
            </s:Body>
        </s:Envelope>"#;

        let groups = parse_zone_group_state_xml(soap).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].coordinator_uuid, "RINCON_AAA");
        assert_eq!(groups[0].coordinator_name, "Living Room");
        assert_eq!(groups[0].members.len(), 2);
        assert!(groups[0].members[0].is_coordinator);
        assert_eq!(groups[0].members[1].room_name, "Kitchen");
        assert!(!groups[0].members[1].is_coordinator);
    }
}
