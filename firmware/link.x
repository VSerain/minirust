/* La boot ROM copie le code à 0x03050000 et les données à 0x03004000, puis démarre
   avec la pile et le point d'entrée trouvés dans les deux premiers mots des données.
   148 Ko de code (128 Ko jusqu'au 18/11/2026, devenus trop justes). La pile suit, de
   0x03075000 à 0x0307F000, puis la pochette décodée à 0x0307F000 (voir engine/cover),
   loin sous la fin de la SRAM (0x030A0000). Au-delà de 148 Ko, voir pack_firmware.py :
   l'image rangée à sa place fixe atteindrait la fin de la SRAM. */
MEMORY
{
  CODE (rx) : ORIGIN = 0x03050000, LENGTH = 0x25000
  DATA (rw) : ORIGIN = 0x03004000, LENGTH = 0x48000
}

ENTRY(start);

SECTIONS
{
  .text : { KEEP(*(.vectors)) *(.text .text.*) *(.rodata .rodata.*) } > CODE
  .data : { KEEP(*(.entry)) *(.data .data.*) } > DATA
  .bss (NOLOAD) : { . = ALIGN(4); __bss_start = .; *(.bss .bss.*) *(COMMON) . = ALIGN(4); __bss_end = .; } > DATA
  /DISCARD/ : { *(.ARM.exidx*) *(.ARM.extab*) *(.comment) }
}
