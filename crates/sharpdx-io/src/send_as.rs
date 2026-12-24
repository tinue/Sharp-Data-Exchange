//! The forms a `put` can send a file in, for a user interface that offers them: what fits the
//! file, its computer and the link, and why the others don't.

use sharpdx::decide::{computer_name, Kind};
use sharpdx::detect::Content;
use sharpdx::registry::Device;
use sharpdx::{msg, Message};

use crate::examine::Addresses;
use crate::link::Link;
use crate::settings::Output;

/// What becomes of a file on its way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// A listing, a Reserve Area or variables, tokenized behind a header.
    Tokenized,
    /// A listing line by line; the pocket computer tokenizes it.
    Text,
    AsIs,
    Assembled,
    /// Bytes behind a machine code header with the address given.
    AddHeader,
    /// Bytes without a header (`--raw`).
    Raw,
    /// A cassette WAV, decoded and sent or played anew.
    Decoded,
    /// Text in the Sharp character set and with its line ends.
    SharpText,
}

impl Form {
    /// The stable name.
    pub fn key(self) -> &'static str {
        match self {
            Form::Tokenized => "tokenized",
            Form::Text => "text",
            Form::AsIs => "as-is",
            Form::Assembled => "assembled",
            Form::AddHeader => "add-header",
            Form::Raw => "raw",
            Form::Decoded => "decoded",
            Form::SharpText => "sharp-text",
        }
    }

    /// What it is called, in a choice and in the decision line.
    pub fn term(self) -> Message {
        match self {
            Form::Tokenized => msg::send_tokenized(),
            Form::Text => msg::send_text(),
            Form::AsIs => msg::send_as_is(),
            Form::Assembled => msg::send_assembled(),
            Form::AddHeader => msg::send_add_header(),
            Form::Raw => msg::send_raw(),
            Form::Decoded => msg::send_decoded(),
            Form::SharpText => msg::send_sharp_text(),
        }
    }

    /// One line on what is sent.
    pub fn about(self) -> Message {
        match self {
            Form::Tokenized => msg::send_tokenized_about(),
            Form::Text => msg::send_text_about(),
            Form::AsIs => msg::send_as_is_about(),
            Form::Assembled => msg::send_assembled_about(),
            Form::AddHeader => msg::send_add_header_about(),
            Form::Raw => msg::send_raw_about(),
            Form::Decoded => msg::send_decoded_about(),
            Form::SharpText => msg::send_sharp_text_about(),
        }
    }

    /// What a [`crate::put::Request`] needs to ask for it.
    pub fn format(self) -> Option<Output> {
        match self {
            Form::Tokenized => Some(Output::Binary),
            Form::Text => Some(Output::Ascii),
            _ => None,
        }
    }
}

/// What a `get` writes a program as.
#[derive(Clone, Debug)]
pub struct Written {
    pub format: Output,
    pub title: Message,
    pub about: Message,
}

/// The formats of a `get`, the usual one first.
pub fn written() -> Vec<Written> {
    vec![
        Written { format: Output::Ascii, title: msg::receive_listing(), about: msg::receive_listing_about() },
        Written { format: Output::Binary, title: msg::receive_unchanged(), about: msg::receive_unchanged_about() },
        Written { format: Output::Wav, title: msg::receive_tape(), about: msg::receive_tape_about() },
    ]
}

/// A form to choose.
#[derive(Clone, Debug)]
pub struct Offer {
    pub form: Form,
    /// The addresses that can be given.
    pub addresses: Addresses,
    /// Needs a load address.
    pub needs_load: bool,
    /// Why it can't be chosen.
    pub refused: Option<Message>,
}

/// The forms for a file of `kind` (with `assembled` made from an assembly source) to `device`
/// over `link`, the usual one first.
pub fn offers(kind: &Kind, assembled: bool, device: Device, link: Link) -> Vec<Offer> {
    let tape = link == Link::Audio;
    // Where the computer's files have a place for them.
    let both = if device.is_sc61860() { Addresses::Load } else { Addresses::LoadAndRun };
    let offer = |form| Offer { form, addresses: Addresses::None, needs_load: false, refused: None };
    let header = matches!(kind.content, Content::Ce158Machine | Content::Pc1600Machine) && !kind.recording;
    if assembled {
        return vec![Offer { addresses: both, ..offer(Form::Assembled) }];
    }
    if kind.wav {
        return vec![offer(Form::Decoded)];
    }
    if kind.recording || kind.bare_basic {
        return vec![offer(Form::AsIs)];
    }
    match kind.content {
        Content::AsciiBasic => {
            let refused = tape.then(msg::send_tape_is_tokenized);
            vec![offer(Form::Tokenized), Offer { refused, ..offer(Form::Text) }]
        }
        Content::Unknown => {
            let refused = tape.then(msg::send_tape_needs_header);
            vec![
                Offer { addresses: both, needs_load: true, ..offer(Form::AddHeader) },
                Offer { refused, ..offer(Form::Raw) },
            ]
        }
        Content::Text => {
            let refused = (tape || (device != Device::Pc1600 && link != Link::Interface)).then(|| msg::send_text_only_pc1600(computer_name(device)));
            vec![Offer { refused, ..offer(Form::SharpText) }]
        }
        _ => vec![Offer { addresses: if header { both } else { Addresses::None }, ..offer(Form::AsIs) }],
    }
}
