//! Lecture de l'en-tête d'un fichier WAV.
//!
//! Un WAV est une suite de blocs : un nom sur 4 octets, une taille sur 4 octets,
//! puis le contenu. `fmt ` décrit le son, `data` contient les échantillons, et
//! d'autres blocs (titre, pochette...) peuvent se glisser entre les deux.
const FORMAT_PCM: u16 = 1;
const FORMAT_EXTENSIBLE: u16 = 0xFFFE;
const CHUNK_HEADER: usize = 8;
const FIRST_CHUNK: usize = 12;

pub struct Format {
    pub hertz: u32,
    /// Position des échantillons dans le premier secteur.
    pub data_offset: usize,
    pub data_size: u32,
}

fn le16(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}

fn le32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// Analyse le début du fichier. `None` si le format n'est pas pris en charge :
/// il faut pour l'instant du PCM 16 bits stéréo.
pub fn parse(head: &[u8]) -> Option<Format> {
    if head.len() < FIRST_CHUNK || &head[..4] != b"RIFF" || &head[8..12] != b"WAVE" {
        return None;
    }
    let mut at = FIRST_CHUNK;
    let mut sound = None;
    while at + CHUNK_HEADER <= head.len() {
        let size = le32(&head[at + 4..]) as usize;
        let body = at + CHUNK_HEADER;
        match &head[at..at + 4] {
            b"fmt " if body + 16 <= head.len() => {
                let tag = le16(&head[body..]);
                let stereo = le16(&head[body + 2..]) == 2;
                let bits16 = le16(&head[body + 14..]) == 16;
                if (tag != FORMAT_PCM && tag != FORMAT_EXTENSIBLE) || !stereo || !bits16 {
                    return None;
                }
                sound = Some(le32(&head[body + 4..]));
            }
            b"data" => {
                return Some(Format { hertz: sound?, data_offset: body, data_size: size as u32 });
            }
            _ => {}
        }
        // Un bloc de taille impaire est suivi d'un octet de remplissage.
        at = body.checked_add(size)?.checked_add(size & 1)?;
    }
    None
}
