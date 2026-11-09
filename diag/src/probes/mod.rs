//! Les mesures, sans rien dessiner. Chacune rend un résultat que `screen` met en page.
//!
//! - `cpu` : modèle du processeur et fréquence réelle ;
//! - `ram` : taille de chaque zone de RAM, trouvée en écrivant puis relisant.
pub mod cpu;
pub mod ram;
