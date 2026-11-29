ENTRY(reset)
SECTIONS {
    .vectors 0 : { KEEP(*(.vectors)) }
    .text : { *(.text*) *(.rodata*) }
    .bss 0x20000000 (NOLOAD) : { *(.bss*) }
    /DISCARD/ : { *(.ARM.exidx*) }
}
