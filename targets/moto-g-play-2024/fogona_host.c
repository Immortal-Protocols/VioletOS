/* Host USB diagnostics tool for VioletOS on Moto G Play 2024 (fogona, 1209:0001).
 * Build: cc -O2 fogona_host.c $(pkg-config --cflags --libs libusb-1.0) -o fogona-host
 */
#include <libusb.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static int dump_req(libusb_device_handle *h, uint8_t req) {
    unsigned char buf[3584];
    for (uint16_t chunk = 0; chunk < 256; chunk += 14) {
        int rc = libusb_control_transfer(h, 0xc0, req, chunk, 0, buf, sizeof(buf), 1000);
        if (rc < 0) return rc;
        if (rc == 0) break;
        fwrite(buf, 1, (size_t)rc, stdout);
        if (rc < (int)sizeof(buf)) break;
    }
    fflush(stdout);
    return 0;
}

int main(int argc, char **argv) {
    const char *cmd = argc > 1 ? argv[1] : "status";
    libusb_context *ctx = NULL;
    if (libusb_init(&ctx) < 0) return 1;

    libusb_device_handle *h = NULL;
    for (int attempt = 0; attempt < 300 && !h; attempt++) {
        libusb_device **list = NULL;
        ssize_t n = libusb_get_device_list(ctx, &list);
        for (ssize_t i = 0; i < n; i++) {
            struct libusb_device_descriptor d;
            if (libusb_get_device_descriptor(list[i], &d) == 0 &&
                d.idVendor == 0x1209 && d.idProduct == 0x0001) {
                if (libusb_open(list[i], &h) == 0) {
                    unsigned char prod[128] = {0};
                    int nprod = libusb_get_string_descriptor_ascii(h, d.iProduct, prod, sizeof(prod));
                    const char product[] = "VioletOS Fogona";
                    if (nprod == (int)sizeof(product) - 1 && memcmp(prod, product, nprod) == 0) {
                        fprintf(stderr, "Connected: '%s' (%04x:%04x)\n", prod, d.idVendor, d.idProduct);
                        break;
                    }
                    libusb_close(h);
                    h = NULL;
                }
            }
        }
        libusb_free_device_list(list, 1);
        if (!h) usleep(100000);
    }
    if (!h) {
        fprintf(stderr, "Timed out waiting for VioletOS fogona (1209:0001)\n");
        libusb_exit(ctx);
        return 2;
    }

    int rc = 0;
    if (strcmp(cmd, "status") == 0) {
        rc = dump_req(h, 0x51);
    } else if (strcmp(cmd, "log") == 0) {
        rc = dump_req(h, 0x52);
    } else if (strcmp(cmd, "all") == 0) {
        rc = dump_req(h, 0x51);
        if (rc == 0) {
            printf("\n=== Kernel/Loader Log ===\n");
            rc = dump_req(h, 0x52);
        }
    } else if (strcmp(cmd, "touch") == 0 && argc >= 5) {
        uint16_t x = (uint16_t)atoi(argv[2]);
        uint16_t y = (uint16_t)atoi(argv[3]);
        uint16_t down = (uint16_t)(atoi(argv[4]) ? 1 : 0);
        rc = libusb_control_transfer(h, 0x40, 0x54, (uint16_t)((x & 0x7fff) | (down << 15)), y, NULL, 0, 1000);
        if (rc == 0) fprintf(stderr, "Injected touch (%u, %u, down=%u)\n", x, y, down);
    } else if (!strcmp(cmd, "route-speaker") || !strcmp(cmd, "route-auto")) {
        rc = libusb_control_transfer(h, 0x40, 0x4e, !strcmp(cmd, "route-speaker"), 0x0400, NULL, 0, 1000);
    } else if (!strcmp(cmd, "mic-record") || !strcmp(cmd, "mic-stop") || !strcmp(cmd, "mic-play")) {
        uint16_t op = !strcmp(cmd, "mic-play") ? 0x0700 : 0x0600;
        uint16_t arg = !strcmp(cmd, "mic-record") ? 2 : 0;
        rc = libusb_control_transfer(h, 0x40, 0x4e, arg, op, NULL, 0, 1000);
    } else if (strcmp(cmd, "screenshot") == 0 && argc >= 3) {
        FILE *f = fopen(argv[2], "wb");
        if (!f) { perror(argv[2]); rc = -1; }
        else {
            fprintf(f, "P6\n360 800\n255\n");
            unsigned char row[1080];
            for (uint16_t y = 0; y < 1600; y += 2) {
                int got = libusb_control_transfer(h, 0xc0, 0x55, y, 0, row, sizeof(row), 1000);
                if (got != (int)sizeof(row)) { rc = got < 0 ? got : LIBUSB_ERROR_IO; break; }
                fwrite(row, 1, sizeof(row), f);
            }
            fclose(f);
            if (rc == 0) fprintf(stderr, "Saved 360x800 screenshot to %s\n", argv[2]);
        }
    } else if (strcmp(cmd, "reboot-bootloader") == 0) {
        rc = libusb_control_transfer(h, 0x40, 0x5e, 0, 0, NULL, 0, 500);
        if (rc == 0) fprintf(stderr, "Sent reboot-bootloader (0x5e)\n");
    } else if (strcmp(cmd, "reboot") == 0) {
        rc = libusb_control_transfer(h, 0x40, 0x5f, 0, 0, NULL, 0, 500);
        if (rc == 0) fprintf(stderr, "Sent reboot (0x5f)\n");
    } else {
        rc = LIBUSB_ERROR_INVALID_PARAM;
        fprintf(stderr, "Usage: %s [status|log|all|touch X Y DOWN|mic-record|mic-stop|mic-play|reboot-bootloader|reboot]\n", argv[0]);
    }

    if (rc < 0) fprintf(stderr, "%s: %s\n", cmd, libusb_error_name(rc));
    libusb_close(h);
    libusb_exit(ctx);
    return rc < 0 ? 1 : 0;
}
