/* Two-node CC2538 demo. Build once with -DTRANSMITTER and once without. */
#include <stdint.h>

#define MMIO(address) (*(volatile uint32_t *)(address))
#define RADIO 0x40088000u
#define UART  0x4000C000u
#define FIFO MMIO(RADIO + 0x828)

void reset(void);
void systick(void);
__attribute__((section(".vectors"), used))
const uintptr_t vectors[16] = {
    [0] = 0x2003FFF8u,
    [1] = (uintptr_t)reset,
    [15] = (uintptr_t)systick,
};

static void print(const char *text)
{
    while (*text) MMIO(UART) = (uint8_t)*text++;
}

static void packet_id(uint32_t id)
{
    static const char digits[] = "0123456789abcdef";
    for (int shift = 28; shift >= 0; shift -= 4) {
        MMIO(UART) = (uint8_t)digits[(id >> shift) & 15];
    }
    print("\"}\r\n");
}

void reset(void)
{
    MMIO(UART + 0x2C) = 0x60;
    MMIO(UART + 0x30) = 0x301;
    MMIO(RADIO + 0x600) = 0; /* Firmware checks the destination. */
    MMIO(RADIO + 0x838) = 0xE3;
#ifdef TRANSMITTER
    MMIO(0xE000E014) = 499999;
#else
    MMIO(0xE000E014) = 4999;
#endif
    MMIO(0xE000E018) = 0;
    MMIO(0xE000E010) = 7;
    for (;;) __asm__ volatile ("wfi");
}

void systick(void)
{
#ifdef TRANSMITTER
    static uint32_t attempt;
    const uint32_t id = ++attempt;
    /* Data frame, short destination 0x0002 on PAN 0x1234. */
    const uint8_t data[] = {
        0x01, 0x08, (uint8_t)id, 0x34, 0x12, 0x02, 0, 'R', 'G',
        id & 255, (id >> 8) & 255, (id >> 16) & 255, id >> 24,
    };
    print("REDGE_EVENT {\"kind\":\"tx\",\"node\":\"sender\",\"peer\":\"receiver\",\"bytes\":6,\"packet\":\"");
    packet_id(id);
    MMIO(RADIO + 0x838) = 0xEE;
    FIFO = sizeof data + 2;
    for (unsigned i = 0; i < sizeof data; ++i) FIFO = data[i];
    MMIO(RADIO + 0x838) = 0xE9;
    MMIO(RADIO + 0x838) = 0xE3;
#else
    while (MMIO(RADIO + 0x66C)) {
        const uint8_t length = FIFO;
        uint8_t data[15];
        for (unsigned i = 0; i < length; ++i) {
            const uint8_t byte = FIFO;
            if (i < sizeof data) data[i] = byte;
        }
        if (length != sizeof data || data[0] != 0x01 || data[1] != 0x08 ||
            data[3] != 0x34 || data[4] != 0x12 || data[5] != 0x02 || data[6] != 0 ||
            data[7] != 'R' || data[8] != 'G' || !(data[14] & 0x80)) continue;
        const uint32_t id = data[9] | ((uint32_t)data[10] << 8) |
            ((uint32_t)data[11] << 16) | ((uint32_t)data[12] << 24);
        print("REDGE_EVENT {\"kind\":\"rx\",\"node\":\"receiver\",\"peer\":\"sender\",\"bytes\":6,\"packet\":\"");
        packet_id(id);
    }
#endif
}
