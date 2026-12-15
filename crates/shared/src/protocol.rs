//! Wire messages (plan NETCODE). Versioned, postcard-encoded, every packet
//! < 1200 bytes. Quantized snapshots. Pure data — no sockets live here.
//!
//! Validation contract (server side, plan "Never trust network input"):
//! call [`validate_client_msg`] on every decoded client packet and reject
//! on `Err`. Inputs that pass validation are still run through
//! [`PlayerInput::sanitized`] (see [`sanitize_client_msg`] and
//! `netcode::InputQueue`) before simulation: validation rejects
//! non-finite / zero aim data outright, while `sanitized()` clamps
//! `move_vec` to [-1, 1] and normalises `aim_dir`. Cross-packet seq
//! sanity (duplicates, jumps > 60, rate) is stateful and lives in
//! `netcode::InputQueue`, not here.

use crate::movement::{GrapplePhase, MoveState, PlayerInput};
use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u16 = 1;
pub const MAX_PACKET_BYTES: usize = 1200;

/// ASSUMPTION (plan gives no limits): display-name cap, in chars.
pub const MAX_CLIENT_NAME_LEN: usize = 32;
/// ASSUMPTION: cap for ids carried as strings (weapon / skin).
pub const MAX_ID_LEN: usize = 32;
/// ASSUMPTION: one `InputBatch` carries at most this many inputs.
/// A well-behaved client sends the last 3 unacked inputs every 2 ticks;
/// 60 matches the server seq-jump limit in `netcode::InputQueue`, so a
/// larger batch is treated as flooding rather than redundancy.
pub const MAX_INPUT_BATCH_LEN: usize = 60;
/// Max weapons a player can own at once (slots 1..=3). Server-enforced:
/// a pickup of a new weapon with a full inventory is rejected (no
/// drop/swap in this slice; duplicates still refill).
pub const MAX_OWNED_WEAPONS: usize = 3;
/// Max 3D distance (m) from player origin to a floor-loot point for a
/// legal pickup. Shared so the client's interact prompt and the server's
/// range check agree; the server additionally requires line of sight.
pub const LOOT_PICKUP_RANGE_M: f32 = 3.0;

/// Version gate checked at connect (and on every `Hello`).
pub fn check_version(version: u16) -> bool {
    version == PROTOCOL_VERSION
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ClientMsg {
    Hello {
        version: u16,
        name: String,
    },
    /// Batched every 2 ticks (30 Hz). Carries last 3 unacked inputs.
    InputBatch {
        inputs: Vec<PlayerInput>,
    },
    Fire {
        seq: u32,
        server_time_estimate: f32,
        origin: glam::Vec3,
        dir: glam::Vec3,
        weapon_id: String,
    },
    Ping {
        t: f32,
    },
    /// Reliable discrete event (low frequency).
    Reliable(ReliableClientEvent),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ReliableClientEvent {
    RequestResync,
    ShopPurchase {
        skin_id: String,
    },
    Ready,
    Reload,
    /// Request to equip an owned weapon (by catalog id). Server-validated
    /// (owned, alive, Live, switch cooldown); the verdict is authoritative
    /// via `ReliableServerEvent::WeaponState`.
    SwitchWeapon {
        weapon_id: String,
    },
    /// Request to equip the previously equipped weapon (Q key).
    SwitchWeaponPrevious,
    /// Request to pick up the floor-loot item `loot_id`. Server-validated
    /// (distance + LOS + cooldown + alive + Live); verdict via
    /// `LootPickupResult` (+ `WeaponState`/`LootDespawn` on success).
    PickupLoot {
        loot_id: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotPlayer {
    pub id: u16,
    /// Position quantized to 0.01 m (cm).
    pub pos_cm: [i32; 3],
    /// Velocity quantized to 0.05 m/s.
    pub vel_q: [i16; 3],
    /// Yaw quantized to 1/256 turn.
    pub yaw_q: u16,
    pub health: u8,
    pub shield: u8,
    pub move_state: u8,
    pub grappling: bool,
}

impl SnapshotPlayer {
    pub fn move_state(&self) -> MoveState {
        move_state_from_id(self.move_state)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AckState {
    pub last_seq: u32,
    pub pos_cm: [i32; 3],
    pub vel_q: [i16; 3],
    pub yaw_q: u16,
    pub move_state: u8,
    pub grapple_phase: u8,
    pub health: u8,
    pub shield: u8,
    pub alive: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ServerMsg {
    Welcome {
        player_id: u16,
        protocol: u16,
        tick_rate: u32,
    },
    Ack(AckState),
    Snapshot {
        server_time: f32,
        players: Vec<SnapshotPlayer>,
    },
    Pong {
        t: f32,
        server_time: f32,
    },
    Reliable(ReliableServerEvent),
}

/// One owned weapon slot as synced to its owner (inventory order =
/// slot order, slot 1 first). `reloading` mirrors the server magazine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeaponSlotState {
    pub weapon_id: String,
    pub ammo_left: u32,
    pub reloading: bool,
}

/// One floor-loot weapon pickup on the map. `pos_cm` is quantized like
/// snapshot positions; `ammo_left` is the magazine the loot carries
/// (spawned full; a duplicate pickup applies the ammo rule documented
/// in the server sim).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LootItem {
    pub loot_id: u32,
    pub weapon_id: String,
    pub pos_cm: [i32; 3],
    pub ammo_left: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ReliableServerEvent {
    GrappleConfirm {
        anchor: glam::Vec3,
    },
    GrappleReject,
    Death {
        cause: String,
    },
    Resync {
        pos_cm: [i32; 3],
    },
    HitConfirm {
        seq: u32,
        damage: f32,
        killed: bool,
        ammo_left: u32,
    },
    HitRetract {
        seq: u32,
    },
    /// Another player fired an accepted shot (broadcast to everyone
    /// else within 120 m): drives remote tracers, distant gunfire and
    /// near-miss whiz-bys on the receiving client. `origin` is the
    /// validated eye origin, `dir_milli` the unit direction x1000.
    RemoteShot {
        shooter: u16,
        origin_cm: [i32; 3],
        dir_milli: [i16; 3],
        weapon_id: String,
    },
    MatchEnd {
        winner_id: u16,
    },
    ZoneWarning {
        new_radius: f32,
    },
    ShopResult {
        skin_id: String,
        ok: bool,
        reason: String,
    },
    /// Lobby roster/state broadcast (`state`: 0=Lobby, 1=Countdown,
    /// 2=Live, 3=Ended). `ready` = player ids currently readied.
    LobbyUpdate {
        ready: Vec<u16>,
        total: u16,
        state: u8,
    },
    MatchStart {
        seed: u32,
    },
    AmmoUpdate {
        ammo_left: u32,
        reloading: bool,
    },
    /// Authoritative weapon inventory for this recipient only: owned
    /// slots (in slot order), the equipped weapon, and the weapon
    /// equipped before it (empty = none yet). Sent on join, match
    /// start, every accepted/rejected switch, and every pickup, so a
    /// client can treat it as the resync point for its fire path.
    WeaponState {
        equipped: String,
        previous: String,
        slots: Vec<WeaponSlotState>,
    },
    /// Floor-loot currently (re)spawned on the map. Broadcast on match
    /// start and to late joiners; `LootDespawn` removes picked items.
    LootSpawn {
        items: Vec<LootItem>,
    },
    /// One loot item was picked up and removed from the map.
    LootDespawn {
        loot_id: u32,
    },
    /// Verdict for a `PickupLoot` request. On success it is followed by
    /// `WeaponState` for the picker and `LootDespawn` for everyone.
    LootPickupResult {
        loot_id: u32,
        ok: bool,
        reason: String,
    },
}

pub fn quantize_cm(v: f32) -> i32 {
    (v * 100.0).round() as i32
}
pub fn dequantize_cm(q: i32) -> f32 {
    q as f32 / 100.0
}
pub fn quantize_vel(v: f32) -> i16 {
    (v * 20.0).round().clamp(-32768.0, 32767.0) as i16
}
pub fn dequantize_vel(q: i16) -> f32 {
    q as f32 / 20.0
}
pub fn quantize_yaw(yaw: f32) -> u16 {
    let t = (yaw / std::f32::consts::TAU).fract();
    let t = if t < 0.0 { t + 1.0 } else { t };
    (t * 65536.0) as u16
}
/// Inverse of [`quantize_yaw`]; result is in `[0, TAU)`.
pub fn dequantize_yaw(q: u16) -> f32 {
    q as f32 / 65536.0 * std::f32::consts::TAU
}
pub fn grapple_phase_id(p: GrapplePhase) -> u8 {
    match p {
        GrapplePhase::Ready => 0,
        GrapplePhase::Attached => 1,
        GrapplePhase::Cooldown => 2,
    }
}
pub fn grapple_phase_from_id(id: u8) -> GrapplePhase {
    match id {
        1 => GrapplePhase::Attached,
        2 => GrapplePhase::Cooldown,
        _ => GrapplePhase::Ready,
    }
}
pub fn move_state_id(s: MoveState) -> u8 {
    match s {
        MoveState::Walk => 0,
        MoveState::Sprint => 1,
        MoveState::Airborne => 2,
        MoveState::Sliding => 3,
        MoveState::Mantling => 4,
        MoveState::Dead => 5,
    }
}
pub fn move_state_from_id(id: u8) -> MoveState {
    match id {
        1 => MoveState::Sprint,
        2 => MoveState::Airborne,
        3 => MoveState::Sliding,
        4 => MoveState::Mantling,
        5 => MoveState::Dead,
        _ => MoveState::Walk,
    }
}

// ---------------------------------------------------------------- validation

fn check_id(s: &str, field: &str, max: usize) -> Result<(), String> {
    let n = s.chars().count();
    if n == 0 || n > max {
        return Err(format!("{field} must be 1..={max} chars, got {n}"));
    }
    Ok(())
}

fn check_finite_vec3(v: glam::Vec3, field: &str) -> Result<(), String> {
    if !v.is_finite() {
        return Err(format!("{field} must be finite, got {v:?}"));
    }
    Ok(())
}

fn validate_input(input: &PlayerInput) -> Result<(), String> {
    if !input.move_vec.is_finite() {
        return Err(format!(
            "input seq {}: move_vec must be finite, got {:?}",
            input.seq, input.move_vec
        ));
    }
    check_finite_vec3(input.aim_dir, "aim_dir")?;
    if input.aim_dir.length_squared() < 1e-6 {
        // Stricter than PlayerInput::sanitized (which substitutes NEG_Z):
        // a zero/non-finite aim on the wire is a broken or hostile client.
        return Err(format!("input seq {}: aim_dir must be non-zero", input.seq));
    }
    // move_vec components outside [-1, 1] are NOT rejected here;
    // PlayerInput::sanitized clamps them server-side before simulation.
    Ok(())
}

/// Range/stateless sanity checks for one decoded client packet.
/// Stateful checks (seq duplicates/jumps/rate across packets) belong to
/// `netcode::InputQueue`. Returns `Err(reason)` — the server should drop
/// the packet (and may count the violation) rather than simulate it.
pub fn validate_client_msg(msg: &ClientMsg) -> Result<(), String> {
    match msg {
        ClientMsg::Hello { version, name } => {
            if !check_version(*version) {
                return Err(format!(
                    "unsupported protocol version {version}, expected {PROTOCOL_VERSION}"
                ));
            }
            check_id(name, "client name", MAX_CLIENT_NAME_LEN)
        }
        ClientMsg::InputBatch { inputs } => {
            if inputs.is_empty() {
                return Err("input batch must not be empty".to_string());
            }
            if inputs.len() > MAX_INPUT_BATCH_LEN {
                return Err(format!(
                    "input batch of {} exceeds cap {MAX_INPUT_BATCH_LEN}",
                    inputs.len()
                ));
            }
            for w in inputs.windows(2) {
                if w[1].seq <= w[0].seq {
                    return Err(format!(
                        "input seqs must strictly increase within a batch ({} then {})",
                        w[0].seq, w[1].seq
                    ));
                }
            }
            for input in inputs {
                validate_input(input)?;
            }
            Ok(())
        }
        ClientMsg::Fire {
            server_time_estimate,
            origin,
            dir,
            weapon_id,
            seq: _,
        } => {
            if !server_time_estimate.is_finite() || *server_time_estimate < 0.0 {
                return Err(format!(
                    "server_time_estimate must be finite and >= 0, got {server_time_estimate}"
                ));
            }
            check_finite_vec3(*origin, "fire origin")?;
            check_finite_vec3(*dir, "fire dir")?;
            if dir.length_squared() < 1e-6 {
                return Err("fire dir must be non-zero".to_string());
            }
            check_id(weapon_id, "weapon_id", MAX_ID_LEN)
        }
        ClientMsg::Ping { t } => {
            if !t.is_finite() {
                return Err(format!("ping t must be finite, got {t}"));
            }
            Ok(())
        }
        ClientMsg::Reliable(event) => match event {
            ReliableClientEvent::RequestResync
            | ReliableClientEvent::Ready
            | ReliableClientEvent::Reload
            | ReliableClientEvent::SwitchWeaponPrevious
            | ReliableClientEvent::PickupLoot { .. } => Ok(()),
            ReliableClientEvent::ShopPurchase { skin_id } => {
                check_id(skin_id, "skin_id", MAX_ID_LEN)
            }
            ReliableClientEvent::SwitchWeapon { weapon_id } => {
                check_id(weapon_id, "weapon_id", MAX_ID_LEN)
            }
        },
    }
}

/// Clone with every input run through [`PlayerInput::sanitized`]
/// (move_vec clamped, aim_dir normalised). Non-input messages are
/// returned unchanged. Server order: validate first, then sanitize.
pub fn sanitize_client_msg(msg: &ClientMsg) -> ClientMsg {
    match msg {
        ClientMsg::InputBatch { inputs } => ClientMsg::InputBatch {
            inputs: inputs.iter().map(PlayerInput::sanitized).collect(),
        },
        other => other.clone(),
    }
}

// ------------------------------------------------------------------- encoding

fn encode<T: Serialize>(tag: u8, msg: &T) -> Vec<u8> {
    let mut body = postcard::to_allocvec(msg).expect("postcard encode infallible for our types");
    let mut out = Vec::with_capacity(body.len() + 1);
    out.push(tag);
    out.append(&mut body);
    // Debug builds catch oversized packets (e.g. an unfiltered snapshot)
    // at the source; release builds return the Vec unchanged, as before,
    // so callers must size packets themselves (interest management).
    debug_assert!(
        out.len() <= MAX_PACKET_BYTES,
        "packet of {} bytes exceeds MAX_PACKET_BYTES {MAX_PACKET_BYTES}",
        out.len()
    );
    out
}
fn decode<'a, T: serde::Deserialize<'a>>(tag: u8, bytes: &'a [u8]) -> Result<T, postcard::Error> {
    if bytes.is_empty() || bytes[0] != tag {
        return Err(postcard::Error::DeserializeUnexpectedEnd);
    }
    postcard::from_bytes(&bytes[1..])
}

pub fn encode_client(m: &ClientMsg) -> Vec<u8> {
    encode(1, m)
}
pub fn encode_server(m: &ServerMsg) -> Vec<u8> {
    encode(2, m)
}
pub fn decode_client(b: &[u8]) -> Result<ClientMsg, postcard::Error> {
    decode(1, b)
}
pub fn decode_server(b: &[u8]) -> Result<ServerMsg, postcard::Error> {
    decode(2, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Vec2, Vec3};

    fn good_input(seq: u32) -> PlayerInput {
        let mut i = PlayerInput::neutral(seq);
        i.move_vec = Vec2::new(0.0, 1.0);
        i
    }

    #[test]
    fn packet_size_budget() {
        let snap = ServerMsg::Snapshot {
            server_time: 1.0,
            players: (0..20)
                .map(|i| SnapshotPlayer {
                    id: i,
                    pos_cm: [100, 200, 300],
                    vel_q: [1, 2, 3],
                    yaw_q: 42,
                    health: 100,
                    shield: 50,
                    move_state: 0,
                    grappling: false,
                })
                .collect(),
        };
        let bytes = encode_server(&snap);
        assert!(
            bytes.len() <= MAX_PACKET_BYTES,
            "snapshot {} bytes",
            bytes.len()
        );
        assert_eq!(decode_server(&bytes).unwrap(), snap);
    }

    #[test]
    fn empty_snapshot_encodes_to_seven_bytes_and_roundtrips() {
        // Zero-player boundary: channel tag (1 B) + variant index
        // (1 B) + server_time f32 (4 B) + vec length varint (1 B).
        let snap = ServerMsg::Snapshot {
            server_time: 0.0,
            players: Vec::new(),
        };
        let bytes = encode_server(&snap);
        assert_eq!(bytes.len(), 7);
        assert_eq!(bytes[0], 2); // server channel tag
        assert_eq!(bytes[1], 2); // Snapshot variant index
        assert_eq!(&bytes[2..6], &0.0f32.to_le_bytes());
        assert_eq!(bytes[6], 0); // zero players
        assert_eq!(decode_server(&bytes).unwrap(), snap);
    }

    #[test]
    fn welcome_and_pong_exact_byte_lengths() {
        // Fixed-shape server messages: Welcome is tag + variant +
        // varints (player 300 = 2 B, protocol 1 = 1 B, tick 60 = 1 B);
        // Pong is tag + variant + two f32s. Both round-trip.
        let welcome = ServerMsg::Welcome {
            player_id: 300,
            protocol: PROTOCOL_VERSION,
            tick_rate: 60,
        };
        let bytes = encode_server(&welcome);
        assert_eq!(bytes.len(), 6);
        assert_eq!(bytes[0], 2); // server channel tag
        assert_eq!(bytes[1], 0); // Welcome variant index
        assert_eq!(decode_server(&bytes).unwrap(), welcome);

        let pong = ServerMsg::Pong {
            t: 1.5,
            server_time: 2.5,
        };
        let bytes = encode_server(&pong);
        assert_eq!(bytes.len(), 10);
        assert_eq!(bytes[0], 2);
        assert_eq!(bytes[1], 3); // Pong variant index
        assert_eq!(decode_server(&bytes).unwrap(), pong);
    }

    #[test]
    fn zeroed_ack_exact_byte_length_and_roundtrip() {
        // Zeroed AckState: channel tag + Ack variant + varint-zero
        // fields (seq, 3x pos_cm, 3x vel_q, yaw, move_state,
        // grapple_phase, health, shield) + bool alive = 15 bytes.
        let ack = ServerMsg::Ack(AckState {
            last_seq: 0,
            pos_cm: [0, 0, 0],
            vel_q: [0, 0, 0],
            yaw_q: 0,
            move_state: 0,
            grapple_phase: 0,
            health: 0,
            shield: 0,
            alive: false,
        });
        let bytes = encode_server(&ack);
        assert_eq!(bytes.len(), 15);
        assert_eq!(bytes[0], 2); // server channel tag
        assert_eq!(bytes[1], 1); // Ack variant index
        assert_eq!(decode_server(&bytes).unwrap(), ack);
    }

    #[test]
    fn maxed_ack_exact_byte_length_and_roundtrip() {
        // Worst-case AckState: every varint field at its maximum.
        // Derivation (mirroring snapshot_worst_case_* below: signed
        // zigzag LEB128, u8/bool fixed single byte in postcard):
        // tag 1 + Ack variant 1 + last_seq u32::MAX varint 5 +
        // pos_cm zigzag varints 5+5+5 (i32::MAX -> zigzag 4294967294,
        // i32::MIN -> 4294967295, i32::MAX again) + vel_q zigzag
        // varints 3+3+3 (i16::MAX -> 65534, i16::MIN -> 65535,
        // i16::MAX) + yaw_q u16::MAX varint 3 +
        // move_state/grapple_phase/health/shield fixed 1 each = 4 +
        // alive bool 1 = 39 bytes total.
        let ack = ServerMsg::Ack(AckState {
            last_seq: u32::MAX,
            pos_cm: [i32::MAX, i32::MIN, i32::MAX],
            vel_q: [i16::MAX, i16::MIN, i16::MAX],
            yaw_q: u16::MAX,
            move_state: u8::MAX,
            grapple_phase: u8::MAX,
            health: u8::MAX,
            shield: u8::MAX,
            alive: true,
        });
        let bytes = encode_server(&ack);
        assert_eq!(bytes.len(), 39);
        assert_eq!(bytes[0], 2); // server channel tag
        assert_eq!(bytes[1], 1); // Ack variant index
        assert_eq!(decode_server(&bytes).unwrap(), ack);
    }

    #[test]
    fn snapshot_worst_case_at_max_players_within_budget() {
        // Worst-case single-snapshot size at the entity cap. The server
        // admits at most `Config::max_players` concurrent players
        // (default 20; server sim rejects joins beyond the cap and
        // builds each recipient's snapshot from that same player set),
        // so a snapshot larger than this cannot be legitimate.
        // Field values maximize postcard varint lengths (7-bit varint,
        // zigzag-coded signed ints) within the ranges the server's
        // snapshot construction can produce:
        // - ids: the 20 largest distinct u16s (server ids are
        //   sequential u16s from 1, so ids this large are reachable
        //   after churn; each >= 16384 encodes in 3 varint bytes).
        // - pos_cm / vel_q: quantized extremes via the saturating /
        //   clamping helpers (i32::MAX/MIN, i16::MAX/MIN).
        // - yaw_q: u16::MAX, the ceiling of `quantize_yaw` output.
        // - health/shield: 255, the server's clamp ceiling.
        // - move_state: `move_state_id(MoveState::Dead)` = 5, the max
        //   valid id; grappling true.
        let max_players = crate::Config::default().max_players;
        let first_id = u16::MAX - max_players as u16 + 1;
        let snap = ServerMsg::Snapshot {
            server_time: 1.0,
            players: (0..max_players)
                .map(|i| SnapshotPlayer {
                    id: first_id + i as u16,
                    pos_cm: [quantize_cm(1e30), quantize_cm(-1e30), quantize_cm(1e30)],
                    vel_q: [
                        quantize_vel(100_000.0),
                        quantize_vel(-100_000.0),
                        quantize_vel(100_000.0),
                    ],
                    yaw_q: u16::MAX,
                    health: 255,
                    shield: 255,
                    move_state: move_state_id(MoveState::Dead),
                    grappling: true,
                })
                .collect(),
        };
        let bytes = encode_server(&snap);
        // Derivation: header = 1 tag byte (encode) + 1 enum variant +
        // 4-byte f32 server_time + 1 vec-length byte (20) = 7.
        // Per player: id 3 + pos_cm 3*5 (i32 extremes zigzag to
        // ~2^32, 5 varint bytes each) + vel_q 3*3 (i16 extremes
        // zigzag to 65534/65535, 3 bytes each) + yaw_q 3 +
        // health/shield/move_state/grappling 1 each (fixed u8/bool)
        // = 34. Total: 7 + 20 * 34 = 687 bytes.
        assert!(
            bytes.len() <= MAX_PACKET_BYTES,
            "worst-case snapshot {} bytes exceeds budget {MAX_PACKET_BYTES}",
            bytes.len()
        );
        assert_eq!(bytes.len(), 687, "worst-case snapshot size pin");
        assert_eq!(decode_server(&bytes).unwrap(), snap);
    }

    #[test]
    fn quantization_round_trip() {
        assert!((dequantize_cm(quantize_cm(12.345)) - 12.35).abs() < 1e-4);
    }

    #[test]
    fn cm_negative_coords() {
        assert_eq!(quantize_cm(-1.234), -123);
        assert!((dequantize_cm(-123) + 1.23).abs() < 1e-6);
        assert_eq!(quantize_cm(-0.004), 0);
        assert_eq!(quantize_cm(-0.006), -1);
        assert!((dequantize_cm(quantize_cm(-45.678)) + 45.68).abs() < 1e-4);
        // Absurd/non-finite magnitudes saturate (Rust float->int
        // casts): huge -> i32 bounds, NaN -> 0.
        assert_eq!(quantize_cm(1e30), i32::MAX);
        assert_eq!(quantize_cm(-1e30), i32::MIN);
        assert_eq!(quantize_cm(f32::INFINITY), i32::MAX);
        assert_eq!(quantize_cm(f32::NEG_INFINITY), i32::MIN);
        assert_eq!(quantize_cm(f32::NAN), 0);
        assert!((dequantize_cm(i32::MAX) - 21474836.48).abs() < 2.0);
    }

    #[test]
    fn vel_clamp() {
        assert_eq!(quantize_vel(100_000.0), i16::MAX);
        assert_eq!(quantize_vel(-100_000.0), i16::MIN);
        assert!((dequantize_vel(i16::MAX) - 1638.35).abs() < 1e-3);
        assert!((dequantize_vel(i16::MIN) + 1638.4).abs() < 1e-3);
        assert_eq!(quantize_vel(0.024), 0);
        assert_eq!(quantize_vel(0.026), 1);
    }

    #[test]
    fn yaw_wrap() {
        use std::f32::consts::{PI, TAU};
        assert_eq!(quantize_yaw(0.0), 0);
        assert_eq!(quantize_yaw(TAU), 0);
        assert_eq!(quantize_yaw(2.0 * TAU), 0);
        assert_eq!(quantize_yaw(PI), 32768);
        assert_eq!(quantize_yaw(-PI / 2.0), 49152);
        // 3*pi wraps to pi.
        assert_eq!(quantize_yaw(3.0 * PI), quantize_yaw(PI));
        assert!((dequantize_yaw(quantize_yaw(PI)) - PI).abs() < 1e-4);
        assert!((dequantize_yaw(49152) - 1.5 * PI).abs() < 1e-5);
        assert!(dequantize_yaw(u16::MAX) < TAU);
        // Non-finite yaw collapses to 0 (fract of NaN/inf is NaN,
        // which casts to 0).
        assert_eq!(quantize_yaw(f32::NAN), 0);
        assert_eq!(quantize_yaw(f32::INFINITY), 0);
        assert_eq!(quantize_yaw(f32::NEG_INFINITY), 0);
    }

    #[test]
    fn check_version_gate() {
        assert!(check_version(PROTOCOL_VERSION));
        assert!(!check_version(0));
        assert!(!check_version(PROTOCOL_VERSION + 1));
    }

    #[test]
    fn decode_rejects_empty_wrong_tag_and_truncated() {
        // Tag byte plus postcard body: empty input and a mismatched
        // tag fail at the tag check; a truncated body fails postcard
        // end-of-input. None of these panic on untrusted bytes.
        assert!(decode_server(&[]).is_err());
        assert!(decode_client(&[]).is_err());
        let hello = ClientMsg::Hello {
            version: PROTOCOL_VERSION,
            name: "ada".to_string(),
        };
        let bytes = encode_client(&hello);
        assert!(decode_server(&bytes).is_err()); // client tag 1 != server tag 2
        let mut truncated = bytes.clone();
        truncated.pop();
        assert!(decode_client(&truncated).is_err());
    }

    #[test]
    fn decode_ignores_version_field_until_validate() {
        // decode() checks only the tag byte: a Hello with a wrong
        // protocol version round-trips through encode/decode, and
        // only validate_client_msg rejects it (check_version).
        let msg = ClientMsg::Hello {
            version: PROTOCOL_VERSION + 41,
            name: "ada".to_string(),
        };
        let bytes = encode_client(&msg);
        assert_eq!(decode_client(&bytes).unwrap(), msg);
        assert!(validate_client_msg(&msg).is_err());
    }

    #[test]
    fn single_input_batch_exact_byte_length() {
        // Client tag + InputBatch variant + vec len + one neutral
        // input (seq varint + move_vec f32x2 + 4 bools + aim f32x3):
        // 1+1+1+1+8+4+12 = 28 bytes for seq 1.
        let msg = ClientMsg::InputBatch {
            inputs: vec![PlayerInput::neutral(1)],
        };
        let bytes = encode_client(&msg);
        assert_eq!(bytes.len(), 28);
        assert_eq!(bytes[0], 1); // client channel tag
        assert_eq!(bytes[1], 1); // InputBatch variant index
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn fire_exact_byte_length_and_roundtrip() {
        // Minimal Fire: client tag + Fire variant + seq varint +
        // time f32 + origin f32x3 + dir f32x3 + weapon len varint:
        // 1+1+1+4+12+12+1 = 32 bytes for seq 1 and empty weapon.
        let msg = ClientMsg::Fire {
            seq: 1,
            server_time_estimate: 0.0,
            origin: glam::Vec3::ZERO,
            dir: glam::Vec3::NEG_Z,
            weapon_id: String::new(),
        };
        let bytes = encode_client(&msg);
        assert_eq!(bytes.len(), 32);
        assert_eq!(bytes[0], 1); // client channel tag
        assert_eq!(bytes[1], 2); // Fire variant index
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn shop_purchase_exact_byte_length_and_roundtrip() {
        // Reliable(ShopPurchase) with a 1-byte skin_id: client tag +
        // ClientMsg::Reliable variant + ReliableClientEvent::ShopPurchase
        // variant + string length varint + payload = 1+1+1+1+1 = 5 bytes.
        let msg = ClientMsg::Reliable(ReliableClientEvent::ShopPurchase {
            skin_id: "a".to_string(),
        });
        let bytes = encode_client(&msg);
        assert_eq!(bytes.len(), 5);
        assert_eq!(bytes[0], 1); // client channel tag
        assert_eq!(bytes[1], 4); // Reliable variant index
        assert_eq!(bytes[2], 1); // ShopPurchase variant index
        assert_eq!(bytes[3], 1); // skin_id length varint
        assert_eq!(bytes[4], b'a'); // skin_id payload
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn ping_and_request_resync_exact_byte_lengths() {
        // Fixed-shape client messages: Ping is client tag + variant +
        // one f32; Reliable(RequestResync) is client tag + ClientMsg
        // variant + ReliableClientEvent variant (unit, no payload).
        // Both round-trip.
        let ping = ClientMsg::Ping { t: 1.5 };
        let bytes = encode_client(&ping);
        assert_eq!(bytes.len(), 6);
        assert_eq!(bytes[0], 1); // client channel tag
        assert_eq!(bytes[1], 3); // Ping variant index
        assert_eq!(&bytes[2..6], &1.5f32.to_le_bytes());
        assert_eq!(decode_client(&bytes).unwrap(), ping);

        let resync = ClientMsg::Reliable(ReliableClientEvent::RequestResync);
        let bytes = encode_client(&resync);
        assert_eq!(bytes.len(), 3);
        assert_eq!(bytes[0], 1); // client channel tag
        assert_eq!(bytes[1], 4); // Reliable variant index
        assert_eq!(bytes[2], 0); // RequestResync variant index
        assert_eq!(decode_client(&bytes).unwrap(), resync);
    }

    #[test]
    fn switch_weapon_previous_exact_bytes() {
        // Reliable(SwitchWeaponPrevious): client tag + Reliable
        // variant (4) + unit variant index 5 = [1, 4, 5].
        let msg = ClientMsg::Reliable(ReliableClientEvent::SwitchWeaponPrevious);
        let bytes = encode_client(&msg);
        assert_eq!(bytes, [1, 4, 5]);
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn pickup_loot_exact_bytes() {
        // Reliable(PickupLoot): client tag + Reliable variant (4) +
        // PickupLoot variant (6) + loot_id varint 300 = [1,4,6,0xAC,0x02].
        let msg = ClientMsg::Reliable(ReliableClientEvent::PickupLoot { loot_id: 300 });
        let bytes = encode_client(&msg);
        assert_eq!(bytes, [1, 4, 6, 0xAC, 0x02]);
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn ready_exact_bytes() {
        // Reliable(Ready): client tag + Reliable variant (4) +
        // Ready variant (2) = [1, 4, 2].
        let msg = ClientMsg::Reliable(ReliableClientEvent::Ready);
        let bytes = encode_client(&msg);
        assert_eq!(bytes, [1, 4, 2]);
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn reload_exact_bytes() {
        // Reliable(Reload): client tag + Reliable variant (4) +
        // Reload variant (3) = [1, 4, 3].
        let msg = ClientMsg::Reliable(ReliableClientEvent::Reload);
        let bytes = encode_client(&msg);
        assert_eq!(bytes, [1, 4, 3]);
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn switch_weapon_exact_bytes() {
        // Reliable(SwitchWeapon): client tag + Reliable variant (4) +
        // SwitchWeapon variant (4) + weapon_id len varint + payload:
        // [1, 4, 4, 1, b'a'] for weapon_id "a".
        let msg = ClientMsg::Reliable(ReliableClientEvent::SwitchWeapon {
            weapon_id: "a".to_string(),
        });
        let bytes = encode_client(&msg);
        assert_eq!(bytes, [1, 4, 4, 1, b'a']);
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn decode_ignores_trailing_bytes_both_directions() {
        // CHARACTERIZATION pin (tests-only, not a strictness endorsement):
        // `decode` passes `&bytes[1..]` to `postcard::from_bytes`
        // (postcard 1.2.0 per Cargo.lock). That API deserializes one `T`
        // and returns it without checking the slice is exhausted; its
        // docs state the "unused portion (if any) ... is not returned"
        // (contrast `take_from_bytes`, which returns the remainder). The
        // wrapper itself only checks empty/wrong-tag, and no module doc
        // claims exact-length rejection, so bytes after the first
        // complete packet are silently ignored in BOTH directions (the
        // wrapper is shared). Callers decode once per datagram with no
        // framing loop (server `process_packet`, client's per-datagram
        // loop), so a trailing complete second packet is dropped, not
        // dispatched. Forward-compat/laxness implication: garbage
        // suffixes (and any future trailing extension) are tolerated
        // rather than rejected, which masks corruption instead of
        // surfacing it as a drop. Tightening to reject trailing bytes
        // (e.g. `take_from_bytes` + empty-remainder check) would be a
        // deliberate production change and must update this pin.
        let hello = ClientMsg::Hello {
            version: PROTOCOL_VERSION,
            name: "ada".to_string(),
        };
        let mut client_trailing = encode_client(&hello);
        client_trailing.push(0xFF);
        assert_eq!(
            decode_client(&client_trailing),
            Ok(hello.clone()),
            "client packet + 1 garbage trailing byte decodes as the original"
        );

        // Trailing bytes that themselves form a whole second client
        // packet (tag byte included) are still just trailing: there is
        // no framing loop, so only the first packet is returned.
        let ping = ClientMsg::Ping { t: 1.0 };
        let mut client_concatenated = encode_client(&hello);
        client_concatenated.extend_from_slice(&encode_client(&ping));
        assert_eq!(
            decode_client(&client_concatenated),
            Ok(hello.clone()),
            "client packet + whole second packet returns only the first"
        );

        let welcome = ServerMsg::Welcome {
            player_id: 7,
            protocol: PROTOCOL_VERSION,
            tick_rate: 30,
        };
        let mut server_trailing = encode_server(&welcome);
        server_trailing.extend_from_slice(&[0xFF, 0x00]);
        assert_eq!(
            decode_server(&server_trailing),
            Ok(welcome.clone()),
            "server packet + trailing garbage bytes decodes as the original"
        );

        let pong = ServerMsg::Pong {
            t: 1.0,
            server_time: 2.0,
        };
        let mut server_concatenated = encode_server(&welcome);
        server_concatenated.extend_from_slice(&encode_server(&pong));
        assert_eq!(
            decode_server(&server_concatenated),
            Ok(welcome),
            "server packet + whole second packet returns only the first"
        );
    }

    #[test]
    fn oversized_hello_decodes_without_packet_size_cap() {
        // CHARACTERIZATION pin (tests-only, not a strictness endorsement):
        // `decode` (shared by both directions) checks only empty /
        // wrong-tag, then hands the rest to postcard; there is no
        // `len <= MAX_PACKET_BYTES` pre-check. So a wire packet over
        // the 1200-byte budget that server snapshots stay under by
        // construction (see `snapshot_worst_case_at_max_players_within_budget`)
        // still decodes on the client->server side: the receiver
        // allocates the 2000-char name first and only then does
        // `validate_client_msg` reject it (`check_id` caps names at
        // `MAX_CLIENT_NAME_LEN` = 32 chars). The module doc's
        // "every packet < 1200 bytes" is thus an encode-side
        // aspiration, not a decode-side bound. Callers decode once
        // per datagram before validation (server `process_packet`),
        // so this allocation-before-validation gap is reachable with
        // purely attacker-controlled bytes.
        //
        // Bytes are built with `postcard::to_allocvec` + the client
        // tag directly, bypassing `encode_client`: in dev builds
        // `encode`'s `debug_assert!` panics above the budget (pinned
        // separately below), and a hostile peer would not use
        // `encode_client` anyway; release `encode` returns the Vec
        // unchanged past the budget (see `encode`).
        //
        // Length derivation (postcard): 1 tag byte + 1 enum-variant
        // byte (Hello = variant 0) + 1 byte for the `version: u16 = 1`
        // varint + 2 bytes for the string-length varint (1195, 1196
        // and 2000 are all > 127 and <= 16383, i.e. two 7-bit varint
        // bytes) + `name_len` bytes = 5 + name_len. Hence 1195 ->
        // exactly `MAX_PACKET_BYTES` (1200) and 1196 / 2000 -> 1201 /
        // 2005: the same decode acceptance on both sides of the
        // server budget number, in contrast to encoded server
        // snapshots, which the budget caps by construction.
        fn raw_client_bytes(msg: &ClientMsg) -> Vec<u8> {
            let mut bytes = vec![1u8];
            bytes.extend_from_slice(&postcard::to_allocvec(msg).expect("postcard encode"));
            bytes
        }

        for (name_len, expected_len) in [(1195usize, 1200usize), (1196, 1201), (2000, 2005)] {
            let msg = ClientMsg::Hello {
                version: PROTOCOL_VERSION,
                name: "x".repeat(name_len),
            };
            let bytes = raw_client_bytes(&msg);
            assert_eq!(
                bytes.len(),
                expected_len,
                "{name_len}-char name: 5 + name_len"
            );
            if name_len == MAX_PACKET_BYTES - 5 {
                assert_eq!(expected_len, MAX_PACKET_BYTES);
                // At the budget the real encoder accepts too (its
                // debug_assert is `<=`), in every profile.
                assert_eq!(encode_client(&msg), bytes);
            }
            assert_eq!(
                decode_client(&bytes),
                Ok(msg.clone()),
                "{expected_len}-byte client packet is not size-rejected at decode"
            );
            // The semantic gate fires only after decode/allocation.
            assert!(
                validate_client_msg(&msg).is_err(),
                "{name_len}-char name exceeds MAX_CLIENT_NAME_LEN"
            );
        }
    }

    // CHARACTERIZATION pins for the encode side of the same gap:
    // `encode` enforces `MAX_PACKET_BYTES` only via `debug_assert!`
    // (see `encode`): dev/test builds panic above 1200 bytes, while
    // release builds return the oversized Vec unchanged (the
    // encoder's own comment says callers must size packets
    // themselves). The cap is a debug-time tripwire for well-behaved
    // encoders, not a wire-format bound: a release-built (or raw
    // postcard) peer emits 2005 bytes for a 2000-char name
    // (5 + 2000, derivation above).
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "exceeds MAX_PACKET_BYTES")]
    fn oversized_hello_encode_client_panics_in_debug() {
        let msg = ClientMsg::Hello {
            version: PROTOCOL_VERSION,
            name: "x".repeat(2000),
        };
        let _ = encode_client(&msg);
    }

    #[cfg(not(debug_assertions))]
    #[test]
    fn oversized_hello_encode_client_returns_vec_in_release() {
        let msg = ClientMsg::Hello {
            version: PROTOCOL_VERSION,
            name: "x".repeat(2000),
        };
        let bytes = encode_client(&msg);
        assert_eq!(bytes.len(), 2005, "5 + 2000-char name, uncapped in release");
        assert_eq!(decode_client(&bytes), Ok(msg));
    }

    #[test]
    fn validate_hello() {
        let ok = ClientMsg::Hello {
            version: PROTOCOL_VERSION,
            name: "ada".to_string(),
        };
        assert!(validate_client_msg(&ok).is_ok());
        let bad_v = ClientMsg::Hello {
            version: 99,
            name: "ada".to_string(),
        };
        assert!(validate_client_msg(&bad_v).unwrap_err().contains("version"));
        let empty = ClientMsg::Hello {
            version: PROTOCOL_VERSION,
            name: String::new(),
        };
        assert!(validate_client_msg(&empty).is_err());
        let long = ClientMsg::Hello {
            version: PROTOCOL_VERSION,
            name: "x".repeat(MAX_CLIENT_NAME_LEN + 1),
        };
        assert!(validate_client_msg(&long).is_err());
        let at_cap = ClientMsg::Hello {
            version: PROTOCOL_VERSION,
            name: "x".repeat(MAX_CLIENT_NAME_LEN),
        };
        assert!(validate_client_msg(&at_cap).is_ok());
    }

    #[test]
    fn validate_input_batch() {
        let ok = ClientMsg::InputBatch {
            inputs: vec![good_input(1), good_input(2), good_input(3)],
        };
        assert!(validate_client_msg(&ok).is_ok());

        let empty = ClientMsg::InputBatch { inputs: vec![] };
        assert!(validate_client_msg(&empty).is_err());

        let dup = ClientMsg::InputBatch {
            inputs: vec![good_input(2), good_input(2)],
        };
        assert!(validate_client_msg(&dup).unwrap_err().contains("strictly"));

        let backwards = ClientMsg::InputBatch {
            inputs: vec![good_input(3), good_input(2)],
        };
        assert!(validate_client_msg(&backwards).is_err());

        let over_cap = ClientMsg::InputBatch {
            inputs: (0..(MAX_INPUT_BATCH_LEN as u32 + 1))
                .map(good_input)
                .collect(),
        };
        assert!(validate_client_msg(&over_cap).is_err());

        let at_cap = ClientMsg::InputBatch {
            inputs: (0..MAX_INPUT_BATCH_LEN as u32).map(good_input).collect(),
        };
        assert!(validate_client_msg(&at_cap).is_ok());
    }

    #[test]
    fn validate_input_ranges_and_sanitize() {
        // Non-finite / zero aim data is rejected outright.
        let mut nan_aim = good_input(1);
        nan_aim.aim_dir = Vec3::new(f32::NAN, 0.0, 0.0);
        assert!(
            validate_client_msg(&ClientMsg::InputBatch {
                inputs: vec![nan_aim]
            })
            .is_err()
        );
        let mut zero_aim = good_input(1);
        zero_aim.aim_dir = Vec3::ZERO;
        assert!(
            validate_client_msg(&ClientMsg::InputBatch {
                inputs: vec![zero_aim]
            })
            .is_err()
        );
        let mut nan_move = good_input(1);
        nan_move.move_vec = Vec2::new(f32::INFINITY, 0.0);
        assert!(
            validate_client_msg(&ClientMsg::InputBatch {
                inputs: vec![nan_move]
            })
            .is_err()
        );

        // Out-of-range but finite move_vec passes validation and is
        // clamped by PlayerInput::sanitized (via sanitize_client_msg).
        let mut wild = good_input(1);
        wild.move_vec = Vec2::new(5.0, -5.0);
        wild.aim_dir = Vec3::new(0.0, 0.0, -2.0);
        let msg = ClientMsg::InputBatch { inputs: vec![wild] };
        assert!(validate_client_msg(&msg).is_ok());
        match sanitize_client_msg(&msg) {
            ClientMsg::InputBatch { inputs } => {
                assert_eq!(inputs[0].move_vec, Vec2::new(1.0, -1.0));
                assert!((inputs[0].aim_dir - Vec3::NEG_Z).length() < 1e-6);
            }
            other => panic!("expected InputBatch, got {other:?}"),
        }
    }

    #[test]
    fn validate_fire_ping_reliable() {
        let ok = ClientMsg::Fire {
            seq: 7,
            server_time_estimate: 12.5,
            origin: Vec3::new(1.0, 2.0, 3.0),
            dir: Vec3::NEG_Z,
            weapon_id: "rifle".to_string(),
        };
        assert!(validate_client_msg(&ok).is_ok());

        let mut bad = ok.clone();
        if let ClientMsg::Fire { origin, .. } = &mut bad {
            *origin = Vec3::new(f32::NAN, 0.0, 0.0);
        }
        assert!(validate_client_msg(&bad).is_err());

        let fire = |seq, t, origin, dir, weapon_id: String| ClientMsg::Fire {
            seq,
            server_time_estimate: t,
            origin,
            dir,
            weapon_id,
        };
        let zero_dir = fire(
            7,
            12.5,
            Vec3::new(1.0, 2.0, 3.0),
            Vec3::ZERO,
            "rifle".into(),
        );
        assert!(validate_client_msg(&zero_dir).is_err());

        let neg_time = fire(
            7,
            -1.0,
            Vec3::new(1.0, 2.0, 3.0),
            Vec3::NEG_Z,
            "rifle".into(),
        );
        assert!(validate_client_msg(&neg_time).is_err());

        let long_weapon = fire(
            7,
            12.5,
            Vec3::new(1.0, 2.0, 3.0),
            Vec3::NEG_Z,
            "w".repeat(MAX_ID_LEN + 1),
        );
        assert!(validate_client_msg(&long_weapon).is_err());

        assert!(validate_client_msg(&ClientMsg::Ping { t: 3.0 }).is_ok());
        assert!(validate_client_msg(&ClientMsg::Ping { t: f32::NAN }).is_err());

        assert!(
            validate_client_msg(&ClientMsg::Reliable(ReliableClientEvent::RequestResync)).is_ok()
        );
        assert!(validate_client_msg(&ClientMsg::Reliable(ReliableClientEvent::Ready)).is_ok());
        assert!(
            validate_client_msg(&ClientMsg::Reliable(ReliableClientEvent::ShopPurchase {
                skin_id: String::new()
            }))
            .is_err()
        );
    }

    #[test]
    fn grapple_reject_exact_byte_length_and_roundtrip() {
        // Smallest ReliableServerEvent: GrappleReject is the only unit
        // variant (no payload). Encoding via encode_server is server
        // tag (1 B) + ServerMsg::Reliable variant index (1 B) +
        // ReliableServerEvent::GrappleReject variant index (1 B) +
        // 0 payload bytes = 3 bytes total.
        let msg = ServerMsg::Reliable(ReliableServerEvent::GrappleReject);
        let bytes = encode_server(&msg);
        assert_eq!(bytes.len(), 1 + 1 + 1);
        assert_eq!(bytes[0], 2); // server channel tag
        assert_eq!(bytes[1], 4); // ServerMsg::Reliable variant index
        assert_eq!(bytes[2], 1); // GrappleReject variant index
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn grapple_confirm_exact_byte_length_and_roundtrip() {
        // Encoding via encode_server is server tag (1 B) +
        // ServerMsg::Reliable variant index (1 B) +
        // ReliableServerEvent::GrappleConfirm variant index (1 B) +
        // anchor Vec3 payload 3 x f32 LE (12 B) = 15 bytes total.
        // glam::Vec3 serializes as a tuple struct of x/y/z, which
        // postcard encodes with no length prefix (unlike a seq).
        let msg = ServerMsg::Reliable(ReliableServerEvent::GrappleConfirm { anchor: Vec3::ZERO });
        let bytes = encode_server(&msg);
        assert_eq!(bytes.len(), 1 + 1 + 1 + 12);
        assert_eq!(bytes[0], 2); // server channel tag
        assert_eq!(bytes[1], 4); // ServerMsg::Reliable variant index
        assert_eq!(bytes[2], 0); // GrappleConfirm variant index
        assert!(bytes[3..].iter().all(|&b| b == 0)); // zero Vec3 anchor payload
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn death_exact_byte_length_and_roundtrip() {
        // Reliable(Death) with an empty cause: server tag (1 B) +
        // ServerMsg::Reliable variant index (1 B) +
        // ReliableServerEvent::Death variant index (1 B) + String
        // length varint 0 (1 B) + 0 payload bytes = [2, 4, 2, 0].
        let msg = ServerMsg::Reliable(ReliableServerEvent::Death {
            cause: String::new(),
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 2, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn hit_retract_exact_bytes() {
        // Reliable(HitRetract): server tag + Reliable variant (4) +
        // HitRetract variant (5) + seq varint 300 = [2,4,5,0xAC,0x02].
        let msg = ServerMsg::Reliable(ReliableServerEvent::HitRetract { seq: 300 });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 5, 0xAC, 0x02]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn match_end_exact_bytes() {
        // Reliable(MatchEnd): server tag + Reliable variant (4) +
        // MatchEnd variant (7) + winner_id varint = [2, 4, 7, 1].
        let msg = ServerMsg::Reliable(ReliableServerEvent::MatchEnd { winner_id: 1 });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 7, 1]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn zone_warning_exact_bytes() {
        // Reliable(ZoneWarning): server tag + Reliable variant (4) +
        // ZoneWarning variant (8) + new_radius f32 LE =
        // [2, 4, 8, 0, 0, 0xC0, 0x3F] for radius 1.5.
        let msg = ServerMsg::Reliable(ReliableServerEvent::ZoneWarning { new_radius: 1.5 });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 8, 0, 0, 0xC0, 0x3F]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn ammo_update_exact_bytes() {
        // Reliable(AmmoUpdate): server tag + Reliable variant (4) +
        // AmmoUpdate variant (12) + ammo varint 300 + reloading bool:
        // [2, 4, 12, 0xAC, 0x02, 0].
        let msg = ServerMsg::Reliable(ReliableServerEvent::AmmoUpdate {
            ammo_left: 300,
            reloading: false,
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 12, 0xAC, 0x02, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn resync_zeroed_exact_bytes() {
        // Reliable(Resync): server tag + Reliable variant (4) +
        // Resync variant (3) + three zero varint pos_cm = [2,4,3,0,0,0].
        let msg = ServerMsg::Reliable(ReliableServerEvent::Resync { pos_cm: [0, 0, 0] });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 3, 0, 0, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn hit_confirm_zeroed_exact_bytes() {
        // Reliable(HitConfirm): server tag + Reliable variant (4) +
        // HitConfirm variant (4) + seq 0 + damage 0.0 f32 + killed
        // false + ammo_left 0 = ten zero-payload bytes after tags.
        let msg = ServerMsg::Reliable(ReliableServerEvent::HitConfirm {
            seq: 0,
            damage: 0.0,
            killed: false,
            ammo_left: 0,
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 4, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn remote_shot_zeroed_exact_bytes() {
        // Reliable(RemoteShot): server tag + Reliable variant (4) +
        // RemoteShot variant (6) + shooter 0 + origin_cm zeros +
        // dir_milli zeros + empty weapon_id length = 11 bytes.
        let msg = ServerMsg::Reliable(ReliableServerEvent::RemoteShot {
            shooter: 0,
            origin_cm: [0, 0, 0],
            dir_milli: [0, 0, 0],
            weapon_id: String::new(),
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 6, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn shop_result_empty_exact_bytes() {
        // Reliable(ShopResult): server tag + Reliable variant (4) +
        // ShopResult variant (9) + empty skin_id len + ok false +
        // empty reason len = [2, 4, 9, 0, 0, 0].
        let msg = ServerMsg::Reliable(ReliableServerEvent::ShopResult {
            skin_id: String::new(),
            ok: false,
            reason: String::new(),
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 9, 0, 0, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn lobby_update_empty_exact_bytes() {
        // Reliable(LobbyUpdate): server tag + Reliable variant (4) +
        // LobbyUpdate variant (10) + empty ready vec len + total 0 +
        // state 0 = [2, 4, 10, 0, 0, 0].
        let msg = ServerMsg::Reliable(ReliableServerEvent::LobbyUpdate {
            ready: vec![],
            total: 0,
            state: 0,
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 10, 0, 0, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn match_start_exact_bytes() {
        // Reliable(MatchStart): server tag + Reliable variant (4) +
        // MatchStart variant (11) + seed varint 300 = [2,4,11,0xAC,0x02].
        let msg = ServerMsg::Reliable(ReliableServerEvent::MatchStart { seed: 300 });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 11, 0xAC, 0x02]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn weapon_state_empty_exact_bytes() {
        // Reliable(WeaponState): server tag + Reliable variant (4) +
        // WeaponState variant (13) + empty equipped len + empty
        // previous len + empty slots vec len = [2, 4, 13, 0, 0, 0].
        let msg = ServerMsg::Reliable(ReliableServerEvent::WeaponState {
            equipped: String::new(),
            previous: String::new(),
            slots: vec![],
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 13, 0, 0, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn loot_spawn_empty_exact_bytes() {
        // Reliable(LootSpawn): server tag + Reliable variant (4) +
        // LootSpawn variant (14) + empty items vec len = [2, 4, 14, 0].
        let msg = ServerMsg::Reliable(ReliableServerEvent::LootSpawn { items: vec![] });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 14, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn loot_despawn_exact_bytes() {
        // Reliable(LootDespawn): server tag + Reliable variant (4) +
        // LootDespawn variant (15) + loot_id varint 300.
        let msg = ServerMsg::Reliable(ReliableServerEvent::LootDespawn { loot_id: 300 });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 15, 0xAC, 0x02]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn loot_pickup_result_exact_bytes() {
        // Reliable(LootPickupResult): server tag + Reliable variant
        // (4) + LootPickupResult variant (16) + loot_id varint 300 +
        // ok false + empty reason len.
        let msg = ServerMsg::Reliable(ReliableServerEvent::LootPickupResult {
            loot_id: 300,
            ok: false,
            reason: String::new(),
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 16, 0xAC, 0x02, 0, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn loot_spawn_one_zeroed_item_exact_bytes() {
        // Reliable(LootSpawn) with one zeroed LootItem: tags + vec
        // len 1 + item fields (loot_id 0, empty weapon_id, pos_cm
        // zeros, ammo_left 0) = [2, 4, 14, 1, 0, 0, 0, 0, 0, 0].
        let msg = ServerMsg::Reliable(ReliableServerEvent::LootSpawn {
            items: vec![LootItem {
                loot_id: 0,
                weapon_id: String::new(),
                pos_cm: [0, 0, 0],
                ammo_left: 0,
            }],
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 14, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn weapon_state_one_zeroed_slot_exact_bytes() {
        // Reliable(WeaponState) with one zeroed slot: tags + empty
        // equipped/previous lens + slots len 1 + slot fields (empty
        // weapon_id, ammo_left 0, reloading false) =
        // [2, 4, 13, 0, 0, 1, 0, 0, 0].
        let msg = ServerMsg::Reliable(ReliableServerEvent::WeaponState {
            equipped: String::new(),
            previous: String::new(),
            slots: vec![WeaponSlotState {
                weapon_id: String::new(),
                ammo_left: 0,
                reloading: false,
            }],
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 13, 0, 0, 1, 0, 0, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn snapshot_one_zeroed_player_exact_bytes() {
        // Snapshot with one zeroed player: server tag + Snapshot
        // variant (2) + server_time 0.0 f32 + players len 1 + player
        // fields (id 0, pos_cm zeros, vel_q zeros, yaw_q 0, health 0,
        // shield 0, move_state 0, grappling false) = 19 bytes.
        let msg = ServerMsg::Snapshot {
            server_time: 0.0,
            players: vec![SnapshotPlayer {
                id: 0,
                pos_cm: [0, 0, 0],
                vel_q: [0, 0, 0],
                yaw_q: 0,
                health: 0,
                shield: 0,
                move_state: 0,
                grappling: false,
            }],
        };
        let bytes = encode_server(&msg);
        assert_eq!(
            bytes,
            [2, 2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn hit_confirm_nonzero_exact_bytes() {
        // Reliable(HitConfirm) nonzero: tags + seq varint 300 +
        // damage 1.5 f32 LE + killed true + ammo_left varint 300.
        let msg = ServerMsg::Reliable(ReliableServerEvent::HitConfirm {
            seq: 300,
            damage: 1.5,
            killed: true,
            ammo_left: 300,
        });
        let bytes = encode_server(&msg);
        assert_eq!(
            bytes,
            [2, 4, 4, 0xAC, 0x02, 0, 0, 0xC0, 0x3F, 1, 0xAC, 0x02]
        );
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn death_one_char_cause_exact_bytes() {
        // Reliable(Death) with cause "x": tags + Death variant (2) +
        // string len 1 + 'x' (120) = [2, 4, 2, 1, 120].
        let msg = ServerMsg::Reliable(ReliableServerEvent::Death {
            cause: "x".to_string(),
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 2, 1, 120]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn grapple_confirm_nonzero_anchor_exact_bytes() {
        // Reliable(GrappleConfirm) anchor (1.0, 2.0, -1.0): tags +
        // three f32 LE payloads = 15 bytes in xyz order.
        let msg = ServerMsg::Reliable(ReliableServerEvent::GrappleConfirm {
            anchor: Vec3::new(1.0, 2.0, -1.0),
        });
        let bytes = encode_server(&msg);
        assert_eq!(
            bytes,
            [2, 4, 0, 0, 0, 0x80, 0x3F, 0, 0, 0, 0x40, 0, 0, 0x80, 0xBF]
        );
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn resync_nonzero_exact_bytes() {
        // Reliable(Resync) pos_cm [300, -1, 0]: tags + i32 varints
        // (300 zigzag-varint [0xD8, 0x04], -1 -> [0x01], 0 -> [0]).
        let msg = ServerMsg::Reliable(ReliableServerEvent::Resync {
            pos_cm: [300, -1, 0],
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 3, 0xD8, 0x04, 0x01, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn shop_result_nonzero_exact_bytes() {
        // Reliable(ShopResult) skin_id "x", ok true, reason "":
        // tags + len 1 + 'x' + true + len 0 = [2, 4, 9, 1, 120, 1, 0].
        let msg = ServerMsg::Reliable(ReliableServerEvent::ShopResult {
            skin_id: "x".to_string(),
            ok: true,
            reason: String::new(),
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 9, 1, 120, 1, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn match_end_winner300_exact_bytes() {
        // Reliable(MatchEnd) winner_id 300: tags + MatchEnd variant
        // (7) + winner varint 300 = [2, 4, 7, 0xAC, 0x02].
        let msg = ServerMsg::Reliable(ReliableServerEvent::MatchEnd { winner_id: 300 });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 7, 0xAC, 0x02]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn remote_shot_nonzero_exact_bytes() {
        // Reliable(RemoteShot) shooter 300, origin_cm [300,-1,0],
        // dir_milli [1000,-1000,0], weapon_id "x": tags + u16 varint
        // + i32 zigzag varints + i16 zigzag varints + string.
        let msg = ServerMsg::Reliable(ReliableServerEvent::RemoteShot {
            shooter: 300,
            origin_cm: [300, -1, 0],
            dir_milli: [1000, -1000, 0],
            weapon_id: "x".to_string(),
        });
        let bytes = encode_server(&msg);
        assert_eq!(
            bytes,
            [
                2, 4, 6, 0xAC, 0x02, 0xD8, 0x04, 0x01, 0x00, 0xD0, 0x0F, 0xCF, 0x0F, 0x00, 1,
                120
            ]
        );
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn lobby_update_nonzero_exact_bytes() {
        // Reliable(LobbyUpdate) ready [300], total 2, state 1:
        // tags + vec len 1 + element varint 300 + total + state.
        let msg = ServerMsg::Reliable(ReliableServerEvent::LobbyUpdate {
            ready: vec![300],
            total: 2,
            state: 1,
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 10, 1, 0xAC, 0x02, 2, 1]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn zone_warning_negative_radius_exact_bytes() {
        // Reliable(ZoneWarning) radius -1.5: tags + ZoneWarning
        // variant (8) + f32 LE -1.5 = [2, 4, 8, 0, 0, 0xC0, 0xBF].
        let msg = ServerMsg::Reliable(ReliableServerEvent::ZoneWarning { new_radius: -1.5 });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 8, 0, 0, 0xC0, 0xBF]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn ammo_update_reloading_exact_bytes() {
        // Reliable(AmmoUpdate) ammo 300 reloading true: tags +
        // ammo varint 300 + bool 1 = [2, 4, 12, 0xAC, 0x02, 1].
        let msg = ServerMsg::Reliable(ReliableServerEvent::AmmoUpdate {
            ammo_left: 300,
            reloading: true,
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 12, 0xAC, 0x02, 1]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn loot_pickup_result_ok_exact_bytes() {
        // Reliable(LootPickupResult) loot 300 ok true reason "x":
        // tags + varint 300 + true + len 1 + 'x' = eight bytes.
        let msg = ServerMsg::Reliable(ReliableServerEvent::LootPickupResult {
            loot_id: 300,
            ok: true,
            reason: "x".to_string(),
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 16, 0xAC, 0x02, 1, 1, 120]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn weapon_state_equipped_exact_bytes() {
        // Reliable(WeaponState) equipped "x", previous "", no slots:
        // tags + len 1 + 'x' + len 0 + vec len 0.
        let msg = ServerMsg::Reliable(ReliableServerEvent::WeaponState {
            equipped: "x".to_string(),
            previous: String::new(),
            slots: vec![],
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 13, 1, 120, 0, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn weapon_state_previous_exact_bytes() {
        // Reliable(WeaponState) equipped "", previous "x", no slots:
        // tags + len 0 + len 1 + 'x' + vec len 0.
        let msg = ServerMsg::Reliable(ReliableServerEvent::WeaponState {
            equipped: String::new(),
            previous: "x".to_string(),
            slots: vec![],
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 13, 0, 1, 120, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn weapon_state_one_slot_nonzero_exact_bytes() {
        // Reliable(WeaponState) one slot weapon "x" ammo 300
        // reloading true, equipped/previous empty: tags + lens +
        // slots len + slot string/varint/bool payload.
        let msg = ServerMsg::Reliable(ReliableServerEvent::WeaponState {
            equipped: String::new(),
            previous: String::new(),
            slots: vec![WeaponSlotState {
                weapon_id: "x".to_string(),
                ammo_left: 300,
                reloading: true,
            }],
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 13, 0, 0, 1, 1, 120, 0xAC, 0x02, 1]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn loot_spawn_one_item_nonzero_exact_bytes() {
        // Reliable(LootSpawn) one item loot 300, weapon "x",
        // pos_cm [300,-1,0], ammo 300: tags + vec len + varint,
        // string, zigzag varints, varint payloads.
        let msg = ServerMsg::Reliable(ReliableServerEvent::LootSpawn {
            items: vec![LootItem {
                loot_id: 300,
                weapon_id: "x".to_string(),
                pos_cm: [300, -1, 0],
                ammo_left: 300,
            }],
        });
        let bytes = encode_server(&msg);
        assert_eq!(
            bytes,
            [2, 4, 14, 1, 0xAC, 0x02, 1, 120, 0xD8, 0x04, 0x01, 0x00, 0xAC, 0x02]
        );
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn snapshot_one_player_nonzero_exact_bytes() {
        // Snapshot one nonzero player: tags + server_time 1.5 f32 +
        // players len 1 + id/pos/vel/yaw varints + u8 fields + bool.
        let msg = ServerMsg::Snapshot {
            server_time: 1.5,
            players: vec![SnapshotPlayer {
                id: 300,
                pos_cm: [300, -1, 0],
                vel_q: [1000, -1000, 0],
                yaw_q: 300,
                health: 100,
                shield: 50,
                move_state: 5,
                grappling: true,
            }],
        };
        let bytes = encode_server(&msg);
        assert_eq!(
            bytes,
            [
                2, 2, 0, 0, 0xC0, 0x3F, 1, 0xAC, 0x02, 0xD8, 0x04, 0x01, 0x00, 0xD0, 0x0F,
                0xCF, 0x0F, 0x00, 0xAC, 0x02, 100, 50, 5, 1
            ]
        );
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn ack_mid_nonzero_exact_bytes() {
        // Ack(AckState) mid values: server tag + Ack variant (1) +
        // seq/pos/vel/yaw varints + move/grapple/health/shield
        // bytes + alive true = twenty bytes.
        let msg = ServerMsg::Ack(AckState {
            last_seq: 300,
            pos_cm: [300, -1, 0],
            vel_q: [1000, -1000, 0],
            yaw_q: 300,
            move_state: 1,
            grapple_phase: 2,
            health: 100,
            shield: 50,
            alive: true,
        });
        let bytes = encode_server(&msg);
        assert_eq!(
            bytes,
            [
                2, 1, 0xAC, 0x02, 0xD8, 0x04, 0x01, 0x00, 0xD0, 0x0F, 0xCF, 0x0F, 0x00,
                0xAC, 0x02, 1, 2, 100, 50, 1
            ]
        );
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn welcome_300s_exact_bytes() {
        // Welcome player/protocol/tick all 300: server tag + Welcome
        // variant (0) + three varint-300 fields = eight bytes.
        let msg = ServerMsg::Welcome {
            player_id: 300,
            protocol: 300,
            tick_rate: 300,
        };
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 0, 0xAC, 0x02, 0xAC, 0x02, 0xAC, 0x02]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn pong_nonzero_exact_bytes() {
        // Pong t 2.5, server_time -0.5: server tag + Pong variant
        // (3) + two f32 LE payloads = ten bytes.
        let msg = ServerMsg::Pong {
            t: 2.5,
            server_time: -0.5,
        };
        let bytes = encode_server(&msg);
        assert_eq!(
            bytes,
            [2, 3, 0, 0, 0x20, 0x40, 0, 0, 0, 0xBF]
        );
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn hello_300_x_exact_bytes() {
        // Hello version 300 name "x": client tag + Hello variant
        // (0) + version varint 300 + name len 1 + 'x' = six bytes.
        let msg = ClientMsg::Hello {
            version: 300,
            name: "x".to_string(),
        };
        let bytes = encode_client(&msg);
        assert_eq!(bytes, [1, 0, 0xAC, 0x02, 1, 120]);
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn ping_negative_exact_bytes() {
        // Ping t -1.5: client tag + Ping variant (3) + f32 LE -1.5.
        let msg = ClientMsg::Ping { t: -1.5 };
        let bytes = encode_client(&msg);
        assert_eq!(bytes, [1, 3, 0, 0, 0xC0, 0xBF]);
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn switch_weapon_x_exact_bytes() {
        // Reliable(SwitchWeapon) weapon "x": client tag + Reliable
        // variant (4) + SwitchWeapon variant (4) + len 1 + 'x'.
        let msg = ClientMsg::Reliable(ReliableClientEvent::SwitchWeapon {
            weapon_id: "x".to_string(),
        });
        let bytes = encode_client(&msg);
        assert_eq!(bytes, [1, 4, 4, 1, 120]);
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn fire_nonzero_exact_bytes() {
        // Fire seq 300, time 1.5, origin (1,2,-1), dir (0,1,0),
        // weapon "x": client tag + Fire variant (2) + varint +
        // floats + string payload = thirty-four bytes.
        let msg = ClientMsg::Fire {
            seq: 300,
            server_time_estimate: 1.5,
            origin: Vec3::new(1.0, 2.0, -1.0),
            dir: Vec3::new(0.0, 1.0, 0.0),
            weapon_id: "x".to_string(),
        };
        let bytes = encode_client(&msg);
        assert_eq!(
            bytes,
            [
                1, 2, 0xAC, 0x02, 0, 0, 0xC0, 0x3F, 0, 0, 0x80, 0x3F, 0, 0, 0, 0x40, 0, 0,
                0x80, 0xBF, 0, 0, 0, 0, 0, 0, 0x80, 0x3F, 0, 0, 0, 0, 1, 120
            ]
        );
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn shop_purchase_z_exact_bytes() {
        // Reliable(ShopPurchase) skin "z": client tag + Reliable
        // variant (4) + ShopPurchase variant (1) + len 1 + 'z'.
        let msg = ClientMsg::Reliable(ReliableClientEvent::ShopPurchase {
            skin_id: "z".to_string(),
        });
        let bytes = encode_client(&msg);
        assert_eq!(bytes, [1, 4, 1, 1, 122]);
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn input_batch_neutral300_exact_bytes() {
        // InputBatch one neutral(300): client tag + InputBatch
        // variant (1) + vec len 1 + seq varint 300 + zero move_vec
        // + four false bools + aim (0,0,-1) = twenty-nine bytes.
        let msg = ClientMsg::InputBatch {
            inputs: vec![PlayerInput::neutral(300)],
        };
        let bytes = encode_client(&msg);
        assert_eq!(
            bytes,
            [
                1, 1, 1, 0xAC, 0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0x80, 0xBF
            ]
        );
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn input_batch_two_neutral_exact_bytes() {
        // InputBatch neutral(300)+neutral(301): client tag +
        // variant (1) + vec len 2 + per-input seq varint + zero
        // move_vec + four false bools + aim (0,0,-1) payloads.
        let msg = ClientMsg::InputBatch {
            inputs: vec![PlayerInput::neutral(300), PlayerInput::neutral(301)],
        };
        let bytes = encode_client(&msg);
        let mut expected = vec![1, 1, 2];
        for seq in [0xAC_u8, 0xAD_u8] {
            expected.extend([seq, 0x02]);
            expected.extend([0_u8; 20]);
            expected.extend([0, 0, 0x80, 0xBF]);
        }
        assert_eq!(bytes, expected);
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn snapshot_two_zeroed_players_exact_bytes() {
        // Snapshot two zeroed players: tags + zero time + players
        // len 2 + twelve zero bytes per player = thirty-one bytes.
        let zeroed = SnapshotPlayer {
            id: 0,
            pos_cm: [0, 0, 0],
            vel_q: [0, 0, 0],
            yaw_q: 0,
            health: 0,
            shield: 0,
            move_state: 0,
            grappling: false,
        };
        let msg = ServerMsg::Snapshot {
            server_time: 0.0,
            players: vec![zeroed.clone(), zeroed],
        };
        let bytes = encode_server(&msg);
        let mut expected = vec![2, 2, 0, 0, 0, 0, 2];
        expected.extend([0_u8; 24]);
        assert_eq!(bytes, expected);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn loot_spawn_two_zeroed_items_exact_bytes() {
        // Reliable(LootSpawn) two zeroed items: tags + items len 2
        // + six zero bytes per item = sixteen bytes.
        let zeroed = LootItem {
            loot_id: 0,
            weapon_id: String::new(),
            pos_cm: [0, 0, 0],
            ammo_left: 0,
        };
        let msg = ServerMsg::Reliable(ReliableServerEvent::LootSpawn {
            items: vec![zeroed.clone(), zeroed],
        });
        let bytes = encode_server(&msg);
        let mut expected = vec![2, 4, 14, 2];
        expected.extend([0_u8; 12]);
        assert_eq!(bytes, expected);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn weapon_state_two_zeroed_slots_exact_bytes() {
        // Reliable(WeaponState) two zeroed slots: tags + empty
        // equipped/previous lens + slots len 2 + three zero bytes
        // per slot = twelve bytes.
        let zeroed = WeaponSlotState {
            weapon_id: String::new(),
            ammo_left: 0,
            reloading: false,
        };
        let msg = ServerMsg::Reliable(ReliableServerEvent::WeaponState {
            equipped: String::new(),
            previous: String::new(),
            slots: vec![zeroed.clone(), zeroed],
        });
        let bytes = encode_server(&msg);
        let mut expected = vec![2, 4, 13, 0, 0, 2];
        expected.extend([0_u8; 6]);
        assert_eq!(bytes, expected);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn lobby_update_two_zero_ready_exact_bytes() {
        // Reliable(LobbyUpdate) ready [0,0], total 0, state 0:
        // tags + vec len 2 + two zero elems + total + state.
        let msg = ServerMsg::Reliable(ReliableServerEvent::LobbyUpdate {
            ready: vec![0, 0],
            total: 0,
            state: 0,
        });
        let bytes = encode_server(&msg);
        assert_eq!(bytes, [2, 4, 10, 2, 0, 0, 0, 0]);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn snapshot_three_zeroed_players_exact_bytes() {
        // Snapshot three zeroed players: tags + zero time + players
        // len 3 + twelve zero bytes per player = forty-three bytes.
        let zeroed = SnapshotPlayer {
            id: 0,
            pos_cm: [0, 0, 0],
            vel_q: [0, 0, 0],
            yaw_q: 0,
            health: 0,
            shield: 0,
            move_state: 0,
            grappling: false,
        };
        let msg = ServerMsg::Snapshot {
            server_time: 0.0,
            players: vec![zeroed.clone(), zeroed.clone(), zeroed],
        };
        let bytes = encode_server(&msg);
        let mut expected = vec![2, 2, 0, 0, 0, 0, 3];
        expected.extend([0_u8; 36]);
        assert_eq!(bytes, expected);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn loot_spawn_two_nonzero_items_exact_bytes() {
        // Reliable(LootSpawn) two identical nonzero items (loot
        // 300, weapon "x", pos [300,-1,0], ammo 300): tags + items
        // len 2 + ten payload bytes per item = twenty-four bytes.
        let item = LootItem {
            loot_id: 300,
            weapon_id: "x".to_string(),
            pos_cm: [300, -1, 0],
            ammo_left: 300,
        };
        let msg = ServerMsg::Reliable(ReliableServerEvent::LootSpawn {
            items: vec![item.clone(), item],
        });
        let bytes = encode_server(&msg);
        let mut expected = vec![2, 4, 14, 2];
        for _ in 0..2 {
            expected.extend([0xAC, 0x02, 1, 120, 0xD8, 0x04, 0x01, 0x00, 0xAC, 0x02]);
        }
        assert_eq!(bytes, expected);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn input_batch_three_neutral_exact_bytes() {
        // InputBatch neutral(300/301/302): client tag + variant
        // (1) + vec len 3 + per-input seq varint + zero move_vec +
        // four false bools + aim (0,0,-1) payloads = 81 bytes.
        let msg = ClientMsg::InputBatch {
            inputs: vec![
                PlayerInput::neutral(300),
                PlayerInput::neutral(301),
                PlayerInput::neutral(302),
            ],
        };
        let bytes = encode_client(&msg);
        let mut expected = vec![1, 1, 3];
        for seq_first in [0xAC_u8, 0xAD_u8, 0xAE_u8] {
            expected.extend([seq_first, 0x02]);
            expected.extend([0_u8; 20]);
            expected.extend([0, 0, 0x80, 0xBF]);
        }
        assert_eq!(bytes, expected);
        assert_eq!(decode_client(&bytes).unwrap(), msg);
    }

    #[test]
    fn weapon_state_two_nonzero_slots_exact_bytes() {
        // Reliable(WeaponState) two identical nonzero slots
        // (weapon "x", ammo 300, reloading): tags + empty
        // equipped/previous + slots len 2 + five bytes per slot.
        let slot = WeaponSlotState {
            weapon_id: "x".to_string(),
            ammo_left: 300,
            reloading: true,
        };
        let msg = ServerMsg::Reliable(ReliableServerEvent::WeaponState {
            equipped: String::new(),
            previous: String::new(),
            slots: vec![slot.clone(), slot],
        });
        let bytes = encode_server(&msg);
        let mut expected = vec![2, 4, 13, 0, 0, 2];
        for _ in 0..2 {
            expected.extend([1, 120, 0xAC, 0x02, 1]);
        }
        assert_eq!(bytes, expected);
        assert_eq!(decode_server(&bytes).unwrap(), msg);
    }

    #[test]
    fn lobby_ammo_round_trip() {
        for msg in [
            ServerMsg::Reliable(ReliableServerEvent::LobbyUpdate {
                ready: vec![1, 2],
                total: 2,
                state: 1,
            }),
            ServerMsg::Reliable(ReliableServerEvent::MatchStart { seed: 1337 }),
            ServerMsg::Reliable(ReliableServerEvent::AmmoUpdate {
                ammo_left: 29,
                reloading: false,
            }),
            ServerMsg::Reliable(ReliableServerEvent::HitConfirm {
                seq: 7,
                damage: 25.0,
                killed: false,
                ammo_left: 29,
            }),
        ] {
            let bytes = encode_server(&msg);
            assert!(bytes.len() <= MAX_PACKET_BYTES);
            assert_eq!(decode_server(&bytes).unwrap(), msg);
        }
        let reload = ClientMsg::Reliable(ReliableClientEvent::Reload);
        assert!(validate_client_msg(&reload).is_ok());
        assert_eq!(decode_client(&encode_client(&reload)).unwrap(), reload);
    }

    #[test]
    fn weapon_switch_and_loot_round_trip_and_validation() {
        // Client requests round-trip and validate.
        for msg in [
            ClientMsg::Reliable(ReliableClientEvent::SwitchWeapon {
                weapon_id: "shotgun".to_string(),
            }),
            ClientMsg::Reliable(ReliableClientEvent::SwitchWeaponPrevious),
            ClientMsg::Reliable(ReliableClientEvent::PickupLoot { loot_id: 3 }),
        ] {
            assert!(validate_client_msg(&msg).is_ok(), "{msg:?}");
            let bytes = encode_client(&msg);
            assert!(bytes.len() <= MAX_PACKET_BYTES);
            assert_eq!(decode_client(&bytes).unwrap(), msg);
        }
        // Empty / over-long weapon ids are rejected at the gate.
        let empty = ClientMsg::Reliable(ReliableClientEvent::SwitchWeapon {
            weapon_id: String::new(),
        });
        assert!(validate_client_msg(&empty).is_err());
        let long = ClientMsg::Reliable(ReliableClientEvent::SwitchWeapon {
            weapon_id: "w".repeat(MAX_ID_LEN + 1),
        });
        assert!(validate_client_msg(&long).is_err());

        // Server sync events round-trip within the packet budget.
        let loot = LootItem {
            loot_id: 2,
            weapon_id: "sniper".to_string(),
            pos_cm: [5_300, 625, 5_200],
            ammo_left: 5,
        };
        for msg in [
            ServerMsg::Reliable(ReliableServerEvent::WeaponState {
                equipped: "rifle".to_string(),
                previous: "shotgun".to_string(),
                slots: vec![
                    WeaponSlotState {
                        weapon_id: "rifle".to_string(),
                        ammo_left: 29,
                        reloading: false,
                    },
                    WeaponSlotState {
                        weapon_id: "shotgun".to_string(),
                        ammo_left: 4,
                        reloading: true,
                    },
                ],
            }),
            ServerMsg::Reliable(ReliableServerEvent::LootSpawn {
                items: vec![loot.clone()],
            }),
            ServerMsg::Reliable(ReliableServerEvent::LootDespawn { loot_id: 2 }),
            ServerMsg::Reliable(ReliableServerEvent::LootPickupResult {
                loot_id: 2,
                ok: false,
                reason: "out of range".to_string(),
            }),
            ServerMsg::Reliable(ReliableServerEvent::RemoteShot {
                shooter: 3,
                origin_cm: [3200, 160, 3200],
                dir_milli: [707, 0, -707],
                weapon_id: "rifle".to_string(),
            }),
        ] {
            let bytes = encode_server(&msg);
            assert!(bytes.len() <= MAX_PACKET_BYTES, "{msg:?}");
            assert_eq!(decode_server(&bytes).unwrap(), msg);
        }
    }

    #[test]
    fn client_round_trip_and_move_state_ids() {
        let msg = ClientMsg::Hello {
            version: PROTOCOL_VERSION,
            name: "ada".to_string(),
        };
        let bytes = encode_client(&msg);
        assert!(bytes.len() <= MAX_PACKET_BYTES);
        assert_eq!(decode_client(&bytes).unwrap(), msg);

        for s in [
            MoveState::Walk,
            MoveState::Sprint,
            MoveState::Airborne,
            MoveState::Sliding,
            MoveState::Mantling,
            MoveState::Dead,
        ] {
            assert_eq!(move_state_from_id(move_state_id(s)), s);
        }
        assert_eq!(move_state_from_id(200), MoveState::Walk);
        assert_eq!(grapple_phase_from_id(200), GrapplePhase::Ready);
        assert_eq!(
            grapple_phase_from_id(grapple_phase_id(GrapplePhase::Attached)),
            GrapplePhase::Attached
        );
    }
}
