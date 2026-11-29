/* CC2538 demo: broadcast a frame and write a UART line every 0.5 virtual s. */
#include <stdint.h>

#define MMIO(address) (*(volatile uint32_t *)(address))
#define RADIO 0x40088000u
#define UART  0x4000C000u

void reset(void);
void systick(void);
__attribute__((section(".vectors"), used))
const uintptr_t vectors[16] = {
    [0] = 0x2003FFF8u,
    [1] = (uintptr_t)reset,
    [15] = (uintptr_t)systick,
};

void reset(void)
{
    MMIO(UART + 0x2C) = 0x60; /* 8 data bits */
    MMIO(UART + 0x30) = 0x301;
    MMIO(RADIO + 0x600) = 0; /* accept broadcasts */
    MMIO(RADIO + 0x838) = 0xE3; /* RX on */
    MMIO(0xE000E014) = 499999;
    MMIO(0xE000E018) = 0;
    MMIO(0xE000E010) = 7;
    for (;;) {
        __asm__ volatile ("wfi");
    }
}

void systick(void)
{
    static uint8_t sequence;
    while (MMIO(RADIO + 0x66C)) {
        (void)MMIO(RADIO + 0x828);
    }
    static const uint8_t fields[] = { 0x01, 0x08, 0, 0x34, 0x12, 0xFF, 0xFF, 'R' };
    MMIO(RADIO + 0x838) = 0xEE; /* flush TX FIFO */
    MMIO(RADIO + 0x828) = sizeof fields + 2;
    for (unsigned i = 0; i < sizeof fields; ++i) {
        MMIO(RADIO + 0x828) = i == 2 ? sequence : fields[i];
    }
    ++sequence;
    MMIO(RADIO + 0x838) = 0xE9; /* transmit */
    MMIO(RADIO + 0x838) = 0xE3;
    for (const char *p = "Redge CC2538: broadcast sent\r\n"; *p; ++p) {
        MMIO(UART) = (uint8_t)*p;
    }
}
