//! Moteur d'exécution, étape 1 de `docs/MOTEURS.md` : les travaux de fond du lecteur sont des
//! tâches, servies par ordre de priorité, chacune quand elle est due.
//!
//! Pour l'instant, les tâches vivent encore dans `ui::context::Context`, qui les exécute
//! (`Context::run_task`) : ce module ne garde que l'ordre, les échéances et, en version
//! `etapes`, la mesure de ce que chaque tâche consomme. Une ligne `TACHES` part toutes les
//! deux secondes sur le port série : temps de chaque tâche, temps hors des tâches (dessin des
//! écrans) et temps passé à dormir. Ensemble, ils couvrent toute la fenêtre.
use minirust_sdk::{clock, interrupts};

/// Les tâches, dans l'ordre où elles passent quand plusieurs sont dues.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Task {
    /// Port série USB et ses commandes (version `etapes` seulement).
    Console,
    /// Lecture : servir le décodeur et remplir l'anneau de son.
    Sound,
    /// Lecture des boutons et des gestes.
    Keys,
    /// Module Bluetooth : sa liaison série se vide souvent.
    Bluetooth,
    /// Veille de l'écran, arrêt automatique, minuterie.
    Timers,
    Battery,
    /// Fond : décodage de la pochette, dans les creux du son.
    Cover,
}

pub const TASKS: [Task; COUNT] = [Task::Console, Task::Sound, Task::Keys, Task::Bluetooth, Task::Timers, Task::Battery, Task::Cover];
const COUNT: usize = 7;

impl Task {
    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// Un ensemble de tâches.
#[derive(Clone, Copy)]
pub struct Tasks(u8);

impl Tasks {
    pub const ALL: Tasks = Tasks((1 << COUNT) - 1);

    pub const fn of(tasks: &[Task]) -> Tasks {
        let mut bits = 0;
        let mut i = 0;
        while i < tasks.len() {
            bits |= tasks[i].bit();
            i += 1;
        }
        Tasks(bits)
    }

    pub fn has(self, task: Task) -> bool {
        self.0 & task.bit() != 0
    }
}

/// Quand une tâche veut repasser.
pub enum Next {
    /// Au prochain tour.
    Now,
    /// Pas avant ce délai, en ms.
    After(u32),
}

pub struct Exec {
    /// Heure à partir de laquelle chaque tâche est due, en ms.
    due: [u32; COUNT],
    #[cfg(feature = "etapes")]
    stats: stats::Stats,
}

impl Exec {
    pub const fn new() -> Exec {
        Exec {
            due: [0; COUNT],
            #[cfg(feature = "etapes")]
            stats: stats::Stats::new(),
        }
    }

    pub fn is_due(&self, task: Task) -> bool {
        clock::now_ms().wrapping_sub(self.due[task as usize]) as i32 >= 0
    }

    /// Début d'un passage de `task`, à rendre à `end`.
    #[inline]
    pub fn begin(&mut self) -> u32 {
        #[cfg(feature = "etapes")]
        return clock::now_us();
        #[cfg(not(feature = "etapes"))]
        0
    }

    /// Fin d'un passage : la tâche dit quand revenir.
    pub fn end(&mut self, task: Task, started: u32, next: Next) {
        #[cfg(feature = "etapes")]
        self.stats.add(task, clock::now_us().wrapping_sub(started));
        let _ = started;
        self.due[task as usize] = match next {
            Next::Now => clock::now_ms(),
            Next::After(ms) => clock::now_ms().wrapping_add(ms),
        };
    }

    /// Dort jusqu'au prochain événement (au plus 10 ms, la période de SysTick).
    pub fn sleep(&mut self) {
        #[cfg(feature = "etapes")]
        let started = clock::now_us();
        interrupts::sleep();
        #[cfg(feature = "etapes")]
        self.stats.slept(clock::now_us().wrapping_sub(started));
    }
}

#[cfg(feature = "etapes")]
pub use stats::last_report;

#[cfg(feature = "etapes")]
mod stats {
    use super::{Task, COUNT};
    use crate::engine::trace;
    use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
    use minirust_sdk::clock;

    const REPORT_MS: u32 = 2000;
    const US_PER_MS: u32 = 1000;

    /// Dernier relevé : sommeil (16 bits du haut) et fenêtre (16 bits du bas), en ms ; et le
    /// nombre de relevés faits. Pour le mode debug (`ui::debug_overlay`).
    static LAST: AtomicU32 = AtomicU32::new(0);
    static REPORTS: AtomicU32 = AtomicU32::new(0);

    /// Numéro du dernier relevé, sommeil et fenêtre en ms.
    pub fn last_report() -> (u32, u32, u32) {
        let last = LAST.load(Relaxed);
        (REPORTS.load(Relaxed), last >> 16, last & 0xFFFF)
    }

    pub struct Stats {
        /// Temps cumulé de chaque tâche depuis le dernier relevé, en µs.
        spent: [u32; COUNT],
        /// Plus long passage de chaque tâche, en µs.
        longest: [u32; COUNT],
        runs: u32,
        slept: u32,
        window_started: u32,
    }

    impl Stats {
        pub const fn new() -> Stats {
            Stats { spent: [0; COUNT], longest: [0; COUNT], runs: 0, slept: 0, window_started: 0 }
        }

        pub fn add(&mut self, task: Task, us: u32) {
            let i = task as usize;
            self.spent[i] = self.spent[i].wrapping_add(us);
            self.longest[i] = self.longest[i].max(us);
            if task == Task::Sound {
                self.runs += 1;
            }
            self.report();
        }

        pub fn slept(&mut self, us: u32) {
            self.slept = self.slept.wrapping_add(us);
        }

        /// Toutes les deux secondes : `TACHES`, puis pour chaque tâche (console, son, touches,
        /// Bluetooth, minuteries, batterie, pochette) son temps en ms et son plus long passage en µs,
        /// puis le sommeil, le reste (dessin des écrans et attentes actives) et le nombre de
        /// passages du son, sur une fenêtre de `FEN` ms.
        fn report(&mut self) {
            let now = clock::now_us();
            let window = now.wrapping_sub(self.window_started);
            if window < REPORT_MS * US_PER_MS {
                return;
            }
            let busy: u32 = self.spent.iter().sum();
            let outside = window.saturating_sub(busy).saturating_sub(self.slept);
            let mut values = [0u32; 2 * COUNT + 4];
            for i in 0..COUNT {
                values[2 * i] = self.spent[i] / US_PER_MS;
                values[2 * i + 1] = self.longest[i];
            }
            values[2 * COUNT] = self.slept / US_PER_MS;
            values[2 * COUNT + 1] = outside / US_PER_MS;
            values[2 * COUNT + 2] = self.runs;
            values[2 * COUNT + 3] = window / US_PER_MS;
            trace::status("TACHES CONS SON TOUCH BT MIN BATT POCH (ms, max us) DORT HORS TOURS FEN", &values);
            LAST.store((self.slept / US_PER_MS) << 16 | (window / US_PER_MS).min(0xFFFF), Relaxed);
            REPORTS.fetch_add(1, Relaxed);
            *self = Stats::new();
            self.window_started = now;
        }
    }
}
