/* La boot ROM copie le code à 0x03050000 et les données à 0x03004000, puis démarre
   avec la pile et le point d'entrée trouvés dans les deux premiers mots des données.
   164 Ko de code (128 Ko jusqu'au 18/11/2026, 148 Ko jusqu'au 19/11/2026). L'origine en
   exécute 160 Ko au même endroit (module 0 de MINIV400 : 0x27F78 octets). La pile suit, de
   0x03079000 à 0x03083000, puis la pochette décodée à 0x03083000 (voir engine/cover), loin
   sous la fin de la SRAM (0x030A0000). Limite : voir pack_firmware.py, le code doit finir
   avant l'endroit où il est rangé (0x030795CC). */
MEMORY
{
  CODE (rx) : ORIGIN = 0x03050000, LENGTH = 0x29000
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
