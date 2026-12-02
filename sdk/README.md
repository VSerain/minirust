# minirust-sdk

Bibliothèque Rust `no_std` pour piloter le matériel de l'Echo Mini.
C'est la seule partie du code qui touche aux registres.

| Module | Rôle |
|---|---|
| `display` | écran 320×170 |
| `keys`, `adc` | boutons, batterie |
| `audio`, `cs43131`, `dma` | sortie son, volume, balance |
| `mmc` | eMMC et microSD |
| `i2c`, `gpio`, `uart`, `mailbox` | bus, broches, debug, messages entre cœurs |
| `power`, `clock` | alimentation, délais |

```rust
use minirust_sdk::{display, keys::Key};

display::init();
display::fill(0, 0, 320, 170, display::rgb(20, 20, 30));
if minirust_sdk::keys::pressed() == Some(Key::Play) { /* ... */ }
```

Validé dans l'émulateur uniquement, jamais sur un vrai lecteur.
