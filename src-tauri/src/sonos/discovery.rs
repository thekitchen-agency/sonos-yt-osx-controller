use crate::sonos::models::SonosDevice;
use crate::streamer::detect_local_lan_ip;
use futures::future::join_all;
use reqwest::Client;
use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::time::Instant;
use url::Url;

const SSDP_MULTICAST_ADDR: &str = "239.255.255.250:1900";
const SSDP_SEARCH_TARGET: &str = "urn:schemas-upnp-org:device:ZonePlayer:1";

/// Build the raw SSDP M-SEARCH UDP datagram payload for Sonos ZonePlayers.
fn build_msearch_packet() -> String {
    format!(
        "M-SEARCH * HTTP/1.1\r\n\
         HOST: {SSDP_MULTICAST_ADDR}\r\n\
         MAN: \"ssdp:discover\"\r\n\
         MX: 2\r\n\
         ST: {SSDP_SEARCH_TARGET}\r\n\
         \r\n"
    )
}

/// Extract the LOCATION HTTP header value from a raw SSDP UDP response.
pub fn parse_location_header(response: &str) -> Option<String> {
    for line in response.lines() {
        let trimmed = line.trim();
        if let Some((key, value)) = trimmed.split_once(':') {
            if key.trim().eq_ignore_ascii_case("location") {
                let loc = value.trim();
                if !loc.is_empty() {
                    return Some(loc.to_string());
                }
            }
        }
    }
    None
}

/// Parse Sonos `device_description.xml` and extract `friendlyName`, `roomName`, `modelName`, and `UDN`.
pub fn parse_device_description_xml(xml: &str, location: &str, ip: &str) -> Option<SonosDevice> {
    let doc = roxmltree::Document::parse(xml).ok()?;

    // Locate the top-level <device> element under <root>
    let root_device = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case("device"))?;

    let get_child_text = |tag: &str| -> Option<String> {
        root_device
            .children()
            .find(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case(tag))
            .and_then(|n| n.text())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };

    let friendly_name = get_child_text("friendlyName")
        .or_else(|| get_child_text("roomName"))
        .unwrap_or_else(|| format!("Sonos ({ip})"));
    let room_name = get_child_text("roomName").unwrap_or_else(|| {
        // Fallback: strip "IP - " prefix if present in friendlyName
        friendly_name
            .split_once(" - ")
            .map(|(_, right)| right.trim().to_string())
            .unwrap_or_else(|| friendly_name.clone())
    });
    let model_name = get_child_text("modelName").unwrap_or_else(|| "Sonos Speaker".to_string());
    let udn = get_child_text("UDN").unwrap_or_else(|| format!("uuid:sonos-{ip}"));

    Some(SonosDevice {
        ip: ip.to_string(),
        friendly_name,
        room_name,
        model_name,
        udn,
        location: location.to_string(),
    })
}

async fn fetch_device_description(client: &Client, location: String) -> Option<SonosDevice> {
    let parsed_url = Url::parse(&location).ok()?;
    let ip = parsed_url.host_str()?.to_string();

    let response = client
        .get(&location)
        .timeout(Duration::from_millis(2500))
        .send()
        .await
        .ok()?;

    if !response.status().is_success() {
        return None;
    }

    let xml_body = response.text().await.ok()?;
    parse_device_description_xml(&xml_body, &location, &ip)
}

/// Fast fallback subnet scan on Sonos port 1400 when SSDP multicast is blocked by macOS/VPN/router.
async fn fallback_subnet_scan(lan_ip: Ipv4Addr) -> Vec<SonosDevice> {
    let [a, b, c, self_last] = lan_ip.octets();
    let client = match Client::builder()
        .connect_timeout(Duration::from_millis(350))
        .timeout(Duration::from_millis(700))
        .build()
    {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };

    let mut found = Vec::new();
    // Scan in batches of 48 hosts to avoid overwhelming the macOS socket table
    let hosts: Vec<u8> = (1u8..=254u8).filter(|&d| d != self_last).collect();
    for chunk in hosts.chunks(48) {
        let tasks = chunk.iter().map(|&d| {
            let url = format!("http://{a}.{b}.{c}.{d}:1400/xml/device_description.xml");
            let c_ref = client.clone();
            async move { fetch_device_description(&c_ref, url).await }
        });
        for dev in join_all(tasks).await.into_iter().flatten() {
            found.push(dev);
        }
    }
    found
}

/// Broadcast an SSDP M-SEARCH multicast query on `239.255.255.250:1900` and fetch metadata
/// for all responding Sonos ZonePlayer devices on the local network.
pub async fn discover_sonos_devices() -> Result<Vec<SonosDevice>, String> {
    let multicast_addr: SocketAddr = SSDP_MULTICAST_ADDR
        .parse()
        .map_err(|e| format!("Invalid multicast address: {e}"))?;

    let lan_ipv4: Option<Ipv4Addr> = detect_local_lan_ip()
        .ok()
        .and_then(|s| s.parse::<Ipv4Addr>().ok());

    let bind_addr: SocketAddr = lan_ipv4
        .map(|ip| SocketAddr::from((ip, 0)))
        .unwrap_or_else(|| SocketAddr::from(([0, 0, 0, 0], 0)));

    let socket = match UdpSocket::bind(bind_addr).await {
        Ok(s) => s,
        Err(_) => UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], 0)))
            .await
            .map_err(|e| format!("Failed to bind UDP socket for SSDP discovery: {e}"))?,
    };

    let _ = socket.set_broadcast(true);
    let _ = socket.set_multicast_ttl_v4(4);

    let packet = build_msearch_packet();
    let mut locations = HashSet::new();
    let mut ssdp_err: Option<String> = None;

    // Send twice to improve reliability over Wi-Fi multicast
    match socket.send_to(packet.as_bytes(), multicast_addr).await {
        Ok(_) => {
            tokio::time::sleep(Duration::from_millis(120)).await;
            let _ = socket.send_to(packet.as_bytes(), multicast_addr).await;

            let mut buf = [0u8; 4096];
            let deadline = Instant::now() + Duration::from_millis(2100);

            loop {
                let now = Instant::now();
                if now >= deadline {
                    break;
                }
                let remaining = deadline - now;

                match tokio::time::timeout(remaining, socket.recv_from(&mut buf)).await {
                    Ok(Ok((len, _addr))) => {
                        if let Ok(text) = std::str::from_utf8(&buf[..len]) {
                            if let Some(location) = parse_location_header(text) {
                                locations.insert(location);
                            }
                        }
                    }
                    Ok(Err(_)) => break,
                    Err(_) => break,
                }
            }
        }
        Err(e) => {
            ssdp_err = Some(format!("Failed to send SSDP M-SEARCH packet: {e}"));
        }
    }

    let mut by_ip: HashMap<String, SonosDevice> = HashMap::new();

    if !locations.is_empty() {
        let client = Client::builder()
            .timeout(Duration::from_millis(2500))
            .build()
            .map_err(|e| format!("Failed to create HTTP client: {e}"))?;

        let tasks = locations
            .into_iter()
            .map(|loc| fetch_device_description(&client, loc));

        for dev in join_all(tasks).await.into_iter().flatten() {
            by_ip.entry(dev.ip.clone()).or_insert(dev);
        }
    }

    // If SSDP multicast failed or returned nothing (e.g. VPN, router IGMP, or macOS Sequoia privacy),
    // fall back to probing Sonos port 1400 on the local /24 subnet.
    if by_ip.is_empty() {
        if let Some(ip) = lan_ipv4 {
            for dev in fallback_subnet_scan(ip).await {
                by_ip.entry(dev.ip.clone()).or_insert(dev);
            }
        }
    }

    if by_ip.is_empty() {
        if let Some(err) = ssdp_err {
            return Err(format!(
                "{err}. Check macOS Settings → Privacy & Security → Local Network and allow Sonos Controller."
            ));
        }
        return Ok(Vec::new());
    }

    let mut devices: Vec<SonosDevice> = by_ip.into_values().collect();
    devices.sort_by(|a, b| {
        a.room_name
            .to_lowercase()
            .cmp(&b.room_name.to_lowercase())
            .then_with(|| a.ip.cmp(&b.ip))
    });

    Ok(devices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_location_header() {
        let raw = "HTTP/1.1 200 OK\r\n\
                   CACHE-CONTROL: max-age = 1800\r\n\
                   LOCATION: http://192.168.1.42:1400/xml/device_description.xml\r\n\
                   ST: urn:schemas-upnp-org:device:ZonePlayer:1\r\n\r\n";
        assert_eq!(
            parse_location_header(raw),
            Some("http://192.168.1.42:1400/xml/device_description.xml".to_string())
        );
    }

    #[test]
    fn test_parse_device_description_xml() {
        let xml = r#"<?xml version="1.0" encoding="utf-8" ?>
        <root xmlns="urn:schemas-upnp-org:device-1-0">
            <device>
                <deviceType>urn:schemas-upnp-org:device:ZonePlayer:1</deviceType>
                <friendlyName>192.168.1.42 - Sonos Era 100</friendlyName>
                <roomName>Studio</roomName>
                <modelName>Sonos Era 100</modelName>
                <UDN>uuid:RINCON_542A1B99999901400</UDN>
            </device>
        </root>"#;

        let device = parse_device_description_xml(
            xml,
            "http://192.168.1.42:1400/xml/device_description.xml",
            "192.168.1.42",
        )
        .expect("should parse valid Sonos XML");

        assert_eq!(device.ip, "192.168.1.42");
        assert_eq!(device.friendly_name, "192.168.1.42 - Sonos Era 100");
        assert_eq!(device.room_name, "Studio");
        assert_eq!(device.model_name, "Sonos Era 100");
        assert_eq!(device.udn, "uuid:RINCON_542A1B99999901400");
    }
}

