//! The network map: where each room and speaker goes in the picture, and the
//! same picture as Mermaid text.
//!
//! This is a logical map. It shows what the household reports: which
//! speakers are rooms, what is bonded to them, how each is linked, and which
//! rooms are playing together. It does not show which wireless speaker relays
//! through which, because speakers do not say.

use crate::model::{self, Room, SpeakerId};
use crate::network::{self, NetworkNode, Role};

/// Height of a card's header: the room's name and how it is linked.
pub const HEADER_HEIGHT: f32 = 46.0;
/// Height of one speaker's box inside a card.
pub const PART_HEIGHT: f32 = 34.0;
/// Space between the boxes in a card, and around them.
pub const PART_GAP: f32 = 6.0;
pub const CARD_PADDING: f32 = 8.0;
/// Space between cards.
const GAP: f32 = 8.0;
/// Where the first card starts, leaving room for the hub above it.
const TOP: f32 = 62.0;
/// Space under the last card.
const BOTTOM: f32 = 12.0;

/// What a card stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Room,
    /// Network equipment, such as a Boost.
    Equipment,
}

/// How much of a card's width a speaker's box takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    Full,
    /// The left or right half of a row shared with the speaker's partner.
    LeftHalf,
    RightHalf,
}

/// One speaker inside a room's card.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub id: SpeakerId,
    /// What the speaker does in the room: "Left", "Subwoofer", "Soundbar".
    pub title: String,
    pub detail: String,
    pub model: String,
    pub span: Span,
    /// Which row of the card the box is on, counting from 0.
    pub row: usize,
    /// Whether the room lists this speaker but it is not answering.
    pub missing: bool,
}

/// A room, or a piece of network equipment, with the speakers that make it up.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// The room's own speaker.
    pub id: SpeakerId,
    pub kind: Kind,
    pub title: String,
    pub detail: String,
    pub model: String,
    pub wired: bool,
    pub playing: bool,
    /// How many other rooms this one is grouped with.
    pub grouped_with: usize,
    /// The speakers in the room, when there is more than one.
    pub parts: Vec<Part>,
    /// Where the card's top edge is, and how tall it is.
    pub top: f32,
    pub height: f32,
}

impl Card {
    /// The vertical centre of the header, where the card's link arrives.
    pub fn anchor(&self) -> f32 {
        self.top + HEADER_HEIGHT / 2.0
    }

    fn rows(&self) -> usize {
        self.parts
            .iter()
            .map(|part| part.row + 1)
            .max()
            .unwrap_or(0)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diagram {
    pub cards: Vec<Card>,
    pub height: f32,
}

impl Diagram {
    /// Every physical speaker on the map, counting each once.
    pub fn devices(&self) -> usize {
        self.cards.iter().map(|card| card.parts.len().max(1)).sum()
    }
}

/// Lays out the map for a household.
///
/// Each room is a card. A room made of several speakers shows them inside:
/// the two of a stereo pair side by side as left and right, likewise a pair
/// of surrounds, with a soundbar above them and a subwoofer beneath.
pub fn layout(nodes: &[NetworkNode], rooms: &[Room]) -> Diagram {
    let mut nodes = nodes.to_vec();
    network::sort(&mut nodes);

    let short_link = |node: &NetworkNode| node.link().replace("channel", "ch");
    let model_of = |node: &NetworkNode| node.model.clone().unwrap_or_default();
    let part = |node: &NetworkNode, title: String, span: Span, row: usize| {
        let model = model_of(node);
        // "Sonos Play:5" says nothing "Play:5" does not, and boxes are narrow.
        let short_model = model.strip_prefix("Sonos ").unwrap_or(&model);
        let detail = match span {
            _ if node.missing => node.link(),
            Span::Full => [short_model, short_link(node).as_str()]
                .into_iter()
                .filter(|piece| !piece.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
            Span::LeftHalf | Span::RightHalf if short_model.is_empty() => short_link(node),
            Span::LeftHalf | Span::RightHalf => short_model.to_owned(),
        };
        Part {
            id: node.id.clone(),
            title,
            detail,
            model,
            span,
            row,
            missing: node.missing,
        }
    };

    let mut cards: Vec<Card> = Vec::new();
    let mut top = TOP;
    // Everything that is not bonded to a speaker on the map gets a card.
    let heads = nodes.iter().filter(|node| {
        node.bonded_to
            .as_ref()
            .is_none_or(|owner| !nodes.iter().any(|other| &other.id == owner))
    });
    for node in heads {
        let model = model_of(node);
        let kind = if node.bonded || !model::plays_audio(&model) {
            Kind::Equipment
        } else {
            Kind::Room
        };
        let bonded: Vec<&NetworkNode> = nodes
            .iter()
            .filter(|other| other.bonded_to.as_ref() == Some(&node.id))
            .collect();
        let with_role = |role: Role| {
            std::iter::once(node)
                .chain(bonded.iter().copied())
                .find(|speaker| speaker.role == Some(role))
        };

        let mut parts: Vec<Part> = Vec::new();
        if !bonded.is_empty() {
            let mut row = 0;
            let mut placed: Vec<&SpeakerId> = Vec::new();
            // A room's own speaker with no side of its own carries the front
            // of the room: the soundbar in a home theatre.
            if node.role.is_none() {
                let title = if bonded.iter().any(|speaker| {
                    matches!(speaker.role, Some(Role::SurroundLeft | Role::SurroundRight))
                }) {
                    "Soundbar"
                } else {
                    "Main speaker"
                };
                parts.push(part(node, title.to_owned(), Span::Full, row));
                placed.push(&node.id);
                row += 1;
            }
            for (left, right) in [
                (Role::Left, Role::Right),
                (Role::SurroundLeft, Role::SurroundRight),
            ] {
                match (with_role(left), with_role(right)) {
                    (Some(a), Some(b)) => {
                        parts.push(part(a, left.short_name().to_owned(), Span::LeftHalf, row));
                        parts.push(part(b, right.short_name().to_owned(), Span::RightHalf, row));
                        placed.extend([&a.id, &b.id]);
                        row += 1;
                    }
                    // Half a pair is still shown, on a row of its own.
                    (Some(only), None) | (None, Some(only)) => {
                        let role = only.role.map_or("Bonded", Role::name);
                        parts.push(part(only, role.to_owned(), Span::Full, row));
                        placed.push(&only.id);
                        row += 1;
                    }
                    (None, None) => {}
                }
            }
            for speaker in std::iter::once(node)
                .chain(bonded.iter().copied())
                .filter(|speaker| !placed.contains(&&speaker.id))
            {
                let role = speaker.role.map_or("Bonded", Role::name);
                parts.push(part(speaker, role.to_owned(), Span::Full, row));
                row += 1;
            }
        }

        let group = rooms
            .iter()
            .find(|room| room.contains(&node.id) && kind == Kind::Room);
        let short_model = model.strip_prefix("Sonos ").unwrap_or(&model);
        // A card showing its speakers leaves the model to them.
        let detail = if parts.is_empty() && !short_model.is_empty() {
            format!("{short_model} · {}", short_link(node))
        } else {
            short_link(node)
        };

        let mut card = Card {
            id: node.id.clone(),
            kind,
            title: if node.room.is_empty() {
                "Unnamed speaker".to_owned()
            } else {
                node.room.clone()
            },
            detail,
            model,
            wired: node.wired,
            playing: group.is_some_and(|room| room.transport.is_active()),
            grouped_with: group.map_or(0, |room| room.members.len().saturating_sub(1)),
            parts,
            top,
            height: HEADER_HEIGHT,
        };
        let rows = card.rows();
        if rows > 0 {
            card.height += rows as f32 * PART_HEIGHT + (rows - 1) as f32 * PART_GAP + CARD_PADDING;
        }
        top += card.height + GAP;
        cards.push(card);
    }

    let height = if cards.is_empty() {
        0.0
    } else {
        top - GAP + BOTTOM
    };
    Diagram { cards, height }
}

/// The map as a Mermaid flowchart, for pasting into anything that draws
/// Mermaid: Obsidian, GitHub, a Pele playground.
pub fn mermaid(nodes: &[NetworkNode], rooms: &[Room]) -> String {
    let mut nodes = nodes.to_vec();
    network::sort(&mut nodes);

    let quote = |text: &str| text.replace('"', "#quot;");
    let index_of = |id: &SpeakerId| nodes.iter().position(|node| &node.id == id);
    // A bonded speaker is filed under its room only if that room is listed.
    let owner = |node: &NetworkNode| node.bonded_to.as_ref().and_then(index_of);
    let label = |node: &NetworkNode| {
        let name = match (owner(node), node.role) {
            (Some(_), Some(role)) => role.name().to_owned(),
            (Some(_), None) => "Bonded".to_owned(),
            (None, _) if node.room.is_empty() => "Unnamed speaker".to_owned(),
            (None, _) => node.room.clone(),
        };
        let model = if node.missing {
            "Not on the network".to_owned()
        } else {
            node.model.clone().unwrap_or_default()
        };
        // A room's own speaker may be one side of a pair.
        let model = match (owner(node), node.role) {
            (None, Some(role)) if !model.is_empty() => format!("{model} · {}", role.name()),
            _ => model,
        };
        [name, model]
            .iter()
            .filter(|line| !line.is_empty())
            .map(|line| quote(line))
            .collect::<Vec<_>>()
            .join("<br/>")
    };

    let mut out = String::from("flowchart LR\n    net((\"Network\"))\n");

    // Each room with bonded speakers becomes a box around them.
    for (index, node) in nodes.iter().enumerate() {
        if owner(node).is_some() {
            continue;
        }
        let bonded: Vec<usize> = (0..nodes.len())
            .filter(|other| owner(&nodes[*other]) == Some(index))
            .collect();
        if bonded.is_empty() {
            out.push_str(&format!("    n{index}[\"{}\"]\n", label(node)));
        } else {
            let title = if node.room.is_empty() {
                "Unnamed speaker"
            } else {
                node.room.as_str()
            };
            out.push_str(&format!("    subgraph g{index}[\"{}\"]\n", quote(title)));
            for member in std::iter::once(index).chain(bonded) {
                out.push_str(&format!(
                    "        n{member}[\"{}\"]\n",
                    label(&nodes[member])
                ));
            }
            out.push_str("    end\n");
        }
    }

    // Thick links are Ethernet, dotted ones wireless.
    for (index, node) in nodes.iter().enumerate() {
        let from = owner(node).map_or("net".to_owned(), |owner| format!("n{owner}"));
        let link = node.link();
        let arrow = if node.wired { "==>" } else { "-.->" };
        out.push_str(&format!(
            "    {from} {arrow}|\"{}\"| n{index}\n",
            quote(&link)
        ));
    }

    for room in rooms.iter().filter(|room| room.is_grouped()) {
        let mut members: Vec<usize> = room
            .members
            .iter()
            .filter_map(|member| index_of(&member.id))
            .collect();
        members.sort_unstable();
        if let [first, rest @ ..] = &members[..] {
            for member in rest {
                out.push_str(&format!("    n{first} <-->|\"plays with\"| n{member}\n"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Member, Transport};

    fn node(id: &str, room: &str, model: &str) -> NetworkNode {
        NetworkNode {
            id: SpeakerId(id.to_owned()),
            room: room.to_owned(),
            model: Some(model.to_owned()),
            ip: None,
            software: None,
            wired: false,
            frequency_mhz: Some(2437),
            bonded: false,
            bonded_to: None,
            missing: false,
            role: None,
            battery: None,
            generation: None,
            microphone: false,
            airplay: false,
        }
    }

    fn bonded(id: &str, room: &str, model: &str, owner: &str, role: Role) -> NetworkNode {
        NetworkNode {
            bonded: true,
            bonded_to: Some(SpeakerId(owner.to_owned())),
            role: Some(role),
            frequency_mhz: Some(5200),
            ..node(id, room, model)
        }
    }

    fn room(members: &[(&str, &str)], transport: Transport) -> Room {
        Room {
            id: SpeakerId(members[0].0.to_owned()),
            members: members
                .iter()
                .map(|(id, name)| Member::new(*id, *name))
                .collect(),
            transport,
            now_playing: None,
            art_url: None,
            volume: 20,
            muted: false,
            mode: Default::default(),
            progress: None,
        }
    }

    fn household() -> (Vec<NetworkNode>, Vec<Room>) {
        let nodes = vec![
            bonded("SUB", "Sub", "Sonos Sub", "ARC", Role::Sub),
            NetworkNode {
                wired: true,
                ..node("ARC", "Lounge", "Sonos Arc")
            },
            node("ONE", "Bathroom", "Sonos One"),
            node("FIVE", "Dining", "Sonos Play:5"),
            NetworkNode {
                bonded: true,
                wired: true,
                ..node("BOOST", "Hall", "Sonos Boost")
            },
        ];
        let rooms = vec![
            room(&[("FIVE", "Dining"), ("ARC", "Lounge")], Transport::Playing),
            room(&[("ONE", "Bathroom")], Transport::Stopped),
        ];
        (nodes, rooms)
    }

    /// Each part as (title, span, row, detail).
    fn parts(card: &Card) -> Vec<(&str, Span, usize, &str)> {
        card.parts
            .iter()
            .map(|part| {
                (
                    part.title.as_str(),
                    part.span,
                    part.row,
                    part.detail.as_str(),
                )
            })
            .collect()
    }

    #[test]
    fn each_room_is_a_card_and_single_speakers_have_no_parts() {
        let (nodes, rooms) = household();
        let diagram = layout(&nodes, &rooms);

        let summary: Vec<(&str, Kind, &str, usize)> = diagram
            .cards
            .iter()
            .map(|card| {
                (
                    card.title.as_str(),
                    card.kind,
                    card.detail.as_str(),
                    card.parts.len(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("Bathroom", Kind::Room, "One · 2.4 GHz · ch 6", 0),
                ("Dining", Kind::Room, "Play:5 · 2.4 GHz · ch 6", 0),
                ("Hall", Kind::Equipment, "Boost · Ethernet", 0),
                // Its speakers are listed inside, so the header leaves the model out.
                ("Lounge", Kind::Room, "Ethernet", 2),
            ]
        );
        assert_eq!(diagram.devices(), 5);
    }

    #[test]
    fn a_soundbar_sits_above_its_surrounds_with_the_sub_beneath() {
        let nodes = vec![
            node("BAR", "Lounge", "Sonos Arc"),
            // Named "Sub" in the household, but it is the Lounge's.
            bonded("S", "Sub", "Sonos Sub", "BAR", Role::Sub),
            bonded("SL", "Lounge", "Sonos One", "BAR", Role::SurroundLeft),
            bonded("SR", "Lounge", "Sonos One", "BAR", Role::SurroundRight),
        ];
        let diagram = layout(&nodes, &[]);
        assert_eq!(diagram.cards.len(), 1);
        assert_eq!(
            parts(&diagram.cards[0]),
            [
                ("Soundbar", Span::Full, 0, "Arc · 2.4 GHz · ch 6"),
                ("Surround L", Span::LeftHalf, 1, "One"),
                ("Surround R", Span::RightHalf, 1, "One"),
                ("Subwoofer", Span::Full, 2, "Sub · 5 GHz · ch 40"),
            ]
        );
    }

    #[test]
    fn a_stereo_pair_sits_side_by_side_with_a_missing_sub_beneath() {
        let nodes = vec![
            NetworkNode {
                role: Some(Role::Left),
                ..node("L", "Dining", "Sonos Play:5")
            },
            bonded("R", "Dining", "Sonos Play:5", "L", Role::Right),
            NetworkNode {
                missing: true,
                model: None,
                frequency_mhz: None,
                ..bonded("S", "Dining", "", "L", Role::Sub)
            },
        ];
        let diagram = layout(&nodes, &[]);
        let card = &diagram.cards[0];
        assert_eq!(
            parts(card),
            [
                // The room's own speaker is the left of the pair.
                ("Left", Span::LeftHalf, 0, "Play:5"),
                ("Right", Span::RightHalf, 0, "Play:5"),
                ("Subwoofer", Span::Full, 1, "Not on the network"),
            ]
        );
        assert!(card.parts[2].missing && !card.parts[0].missing);
        assert_eq!(card.parts[0].id, card.id);
    }

    #[test]
    fn half_a_pair_gets_a_row_to_itself() {
        let nodes = vec![
            node("X", "Study", "Sonos One"),
            bonded("XR", "Study", "Sonos One", "X", Role::Right),
        ];
        let diagram = layout(&nodes, &[]);
        assert_eq!(
            parts(&diagram.cards[0]),
            [
                ("Main speaker", Span::Full, 0, "One · 2.4 GHz · ch 6"),
                ("Right", Span::Full, 1, "One · 5 GHz · ch 40"),
            ]
        );
    }

    #[test]
    fn cards_are_stacked_and_grow_with_their_speakers() {
        let (nodes, rooms) = household();
        let diagram = layout(&nodes, &rooms);

        for pair in diagram.cards.windows(2) {
            let gap = pair[1].top - (pair[0].top + pair[0].height);
            assert!((gap - GAP).abs() < 0.001, "cards are a gap apart");
        }
        let (single, lounge) = (&diagram.cards[0], &diagram.cards[3]);
        assert_eq!(single.height, HEADER_HEIGHT);
        assert_eq!(
            lounge.height,
            HEADER_HEIGHT + 2.0 * PART_HEIGHT + PART_GAP + CARD_PADDING
        );
        assert_eq!(single.anchor(), single.top + HEADER_HEIGHT / 2.0);
        assert_eq!(diagram.height, lounge.top + lounge.height + BOTTOM);
        assert_eq!(layout(&[], &[]), Diagram::default());
    }

    #[test]
    fn cards_know_whether_their_room_is_playing_and_grouped() {
        let (nodes, rooms) = household();
        let diagram = layout(&nodes, &rooms);
        let state: Vec<(&str, bool, usize)> = diagram
            .cards
            .iter()
            .map(|card| (card.title.as_str(), card.playing, card.grouped_with))
            .collect();
        assert_eq!(
            state,
            [
                ("Bathroom", false, 0),
                ("Dining", true, 1),
                // Equipment is never part of a group, whatever a room says.
                ("Hall", false, 0),
                ("Lounge", true, 1),
            ]
        );
    }

    #[test]
    fn mermaid_describes_the_same_map() {
        let (nodes, rooms) = household();
        let expected = r#"flowchart LR
    net(("Network"))
    n0["Bathroom<br/>Sonos One"]
    n1["Dining<br/>Sonos Play:5"]
    n2["Hall<br/>Sonos Boost"]
    subgraph g3["Lounge"]
        n3["Lounge<br/>Sonos Arc"]
        n4["Subwoofer<br/>Sonos Sub"]
    end
    net -.->|"2.4 GHz · channel 6"| n0
    net -.->|"2.4 GHz · channel 6"| n1
    net ==>|"Ethernet"| n2
    net ==>|"Ethernet"| n3
    n3 -.->|"5 GHz · channel 40"| n4
    n1 <-->|"plays with"| n3
"#;
        assert_eq!(mermaid(&nodes, &rooms), expected);
    }

    #[test]
    fn mermaid_marks_sides_and_missing_speakers() {
        let nodes = vec![
            NetworkNode {
                role: Some(Role::Left),
                ..node("L", "The \"Den\"", "Sonos One")
            },
            NetworkNode {
                missing: true,
                model: None,
                frequency_mhz: None,
                ..bonded("S", "Den", "", "L", Role::Sub)
            },
        ];
        let text = mermaid(&nodes, &[]);
        assert!(text.contains(r#"subgraph g0["The #quot;Den#quot;"]"#));
        assert!(text.contains(r#"n0["The #quot;Den#quot;<br/>Sonos One · Left"]"#));
        assert!(text.contains(r#"n1["Subwoofer<br/>Not on the network"]"#));
        assert!(text.contains(r#"n0 -.->|"Not on the network"| n1"#));
    }
}
