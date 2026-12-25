MEMORY {
    /* Pico 2 has 4 MiB flash; reserve the last 64 KiB for persistent storage. */
    FLASH   : ORIGIN = 0x10000000, LENGTH = 4032K
    STORAGE : ORIGIN = 0x103F0000, LENGTH = 64K

    /* RAM consists of 8 banks, SRAM0-SRAM7, with a striped mapping. */
    RAM     : ORIGIN = 0x20000000, LENGTH = 512K

    /* RAM banks 8 and 9 use a direct mapping. */
    SRAM8   : ORIGIN = 0x20080000, LENGTH = 4K
    SRAM9   : ORIGIN = 0x20081000, LENGTH = 4K
}

SECTIONS {
    /* ### Boot ROM info
     *
     * Goes after .vector_table, to keep it in the first 4K of flash
     * where the Boot ROM (and picotool) can find it.
     */
    .start_block : ALIGN(4) {
        __start_block_addr = .;
        KEEP(*(.start_block));
        KEEP(*(.boot_info));
    } > FLASH
} INSERT AFTER .vector_table;

_stext = ADDR(.start_block) + SIZEOF(.start_block);

SECTIONS {
    /* ### Picotool 'Binary Info' Entries */
    .bi_entries : ALIGN(4) {
        __bi_entries_start = .;
        KEEP(*(.bi_entries));
        . = ALIGN(4);
        __bi_entries_end = .;
    } > FLASH
} INSERT AFTER .text;

SECTIONS {
    /* ### Boot ROM extra info */
    .end_block : ALIGN(4) {
        __end_block_addr = .;
        KEEP(*(.end_block));
        __flash_binary_end = .;
    } > FLASH
} INSERT AFTER .gnu.sgstubs;

PROVIDE(start_to_end = __end_block_addr - __start_block_addr);
PROVIDE(end_to_start = __start_block_addr - __end_block_addr);
