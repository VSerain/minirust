/* Programme du cœur 1, chargé par le cœur 0 (`engine/codecs/modules.rs`) : le code à
 * 0x01000000, avec la pile et le point d'entrée dans ses deux premiers mots ; les données à
 * 0x01020000. Toute la RAM est mise à zéro avant la copie, `.bss` compris. Les 256 premiers
 * octets des données restent libres : le cœur 0 y écrivait la table d'horloges des décodeurs
 * d'origine, retirés depuis ; gardés pour ne rien déplacer. */
MEMORY
{
  CODE (rx) : ORIGIN = 0x01000000, LENGTH = 0x20000
  DATA (rw) : ORIGIN = 0x01020000, LENGTH = 0x18000
  /* Puis, jusqu'à 0x01060000 : la mémoire partagée avec le cœur 0 (`core1_api.rs`). */
}

ENTRY(reset);
_stack_top = ORIGIN(DATA) + LENGTH(DATA);

SECTIONS
{
  .text :
  {
    KEEP(*(.vectors));
    *(.text .text.*);
    *(.rodata .rodata.*);
  } > CODE

  .data :
  {
    . = . + 0x100;
    *(.data .data.*);
    . = ALIGN(4);
  } > DATA

  .bss (NOLOAD) :
  {
    *(.bss .bss.* COMMON);
    . = ALIGN(4);
  } > DATA

  /DISCARD/ : { *(.ARM.exidx .ARM.exidx.* .ARM.extab.*) }
}
