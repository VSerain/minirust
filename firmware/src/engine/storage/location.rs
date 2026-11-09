//! Où se trouve-t-on dans les dossiers : le support, puis le chemin et le curseur à
//! chaque niveau. Le lecteur s'en souvient pour rouvrir la liste du morceau en cours.
use super::drives::Drive;

pub const MAX_DEPTH: usize = 8;

#[derive(Clone, Copy)]
pub struct Level {
    pub cluster: u32,
    pub cursor: usize,
}

#[derive(Clone, Copy)]
pub struct Location {
    pub drive: Drive,
    levels: [Level; MAX_DEPTH],
    depth: usize,
}

impl Location {
    /// Racine d'un support, ou dossier de départ.
    pub fn new(drive: Drive, cluster: u32) -> Location {
        Location { drive, levels: [Level { cluster, cursor: 0 }; MAX_DEPTH], depth: 0 }
    }

    pub fn current(&mut self) -> &mut Level {
        &mut self.levels[self.depth]
    }

    pub fn cluster(&self) -> u32 {
        self.levels[self.depth].cluster
    }

    /// Entre dans un sous-dossier. Faux si le chemin est trop profond.
    pub fn enter(&mut self, cluster: u32) -> bool {
        if self.depth + 1 == MAX_DEPTH {
            return false;
        }
        self.depth += 1;
        self.levels[self.depth] = Level { cluster, cursor: 0 };
        true
    }

    /// Remonte d'un niveau. Faux si on était déjà en haut.
    pub fn leave(&mut self) -> bool {
        if self.depth == 0 {
            return false;
        }
        self.depth -= 1;
        true
    }
}
