/* Même placement que le firmware principal : la boot ROM copie le code à 0x03050000 et les
   données à 0x03004000, puis démarre avec la pile et le point d'entrée trouvés dans les deux
   premiers mots des données. La pile occupe 0x03070000 à 0x0307A000. */
MEMORY
{
  CODE (rx) : ORIGIN = 0x03050000, LENGTH = 0x20000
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
