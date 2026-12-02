/* Host USB diagnostics tool for VioletOS on Moto G Play 2024 (fogona, 1209:0001).
 * Build: cc -O2 fogona_host.c $(pkg-config --cflags --libs libusb-1.0) -o fogona-host
 */
#include <libusb.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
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
    } else if (!strncmp(cmd, "bundle-push=", 12)) {
        /* bundle-push=NAME[:TITLE] < FILE.vbdl, as moto-package's: each
         * 64 KiB block as one bulk transfer on EP1 OUT after 0x4b (or, on an
         * image without the endpoint, as 4 KiB control writes, 0x4a), then a
         * commit (0x49) the Open Runtime acknowledges (0x48); an empty block
         * ends it. */
        const char *spec = cmd + 12, *colon = strchr(spec, ':');
        char full[192];
        int fl = colon ? snprintf(full, sizeof full, "bundle/%.*s\t%s", (int)(colon - spec), spec, colon + 1)
                       : snprintf(full, sizeof full, "bundle/%s", spec);
        if (fl < 8 || fl >= (int)sizeof full) { fprintf(stderr, "bundle-push=NAME[:TITLE] < FILE.vbdl\n"); rc = LIBUSB_ERROR_INVALID_PARAM; }
        static unsigned char block[65536];
        size_t total = 0;
        unsigned char state[12];
        int bulk = 0, active = 0;
        struct libusb_config_descriptor *cfg = NULL;
        /* macOS leaves a vendor-class device unconfigured: select the
         * configuration, which also starts the handset's bulk endpoint. */
        if (libusb_get_configuration(h, &active) == 0 && active != 1) libusb_set_configuration(h, 1);
        if (libusb_get_active_config_descriptor(libusb_get_device(h), &cfg) == 0) {
            const struct libusb_interface_descriptor *id = cfg->bNumInterfaces ? &cfg->interface[0].altsetting[0] : NULL;
            for (int e = 0; id && e < id->bNumEndpoints; e++)
                if (id->endpoint[e].bEndpointAddress == 0x01 && (id->endpoint[e].bmAttributes & 3) == 2)
                    bulk = libusb_claim_interface(h, 0) == 0;
            libusb_free_config_descriptor(cfg);
        }
        fprintf(stderr, "Sending over %s transfers\n", bulk ? "bulk" : "control");
        struct timespec t0, t1;
        clock_gettime(CLOCK_MONOTONIC, &t0);
        while (rc >= 0) {
            size_t n = 0, got;
            while (n < sizeof block && (got = fread(block + n, 1, sizeof block - n, stdin)) > 0) n += got;
            if (!n && !total) { fprintf(stderr, "bundle-push: empty input\n"); rc = LIBUSB_ERROR_INVALID_PARAM; break; }
            if (n && bulk) {
                int xfer = 0, w = libusb_control_transfer(h, 0x40, 0x4b, 0, 0, NULL, 0, 3000);
                if (w < 0) { rc = w; break; }
                w = libusb_bulk_transfer(h, 0x01, block, (int)n, &xfer, 5000);
                if (w || xfer != (int)n) { fprintf(stderr, "\nbulk transfer failed (%d, %d of %zu)\n", w, xfer, n); rc = w ? w : LIBUSB_ERROR_IO; break; }
                /* The handset's transfer ends at 64 KiB or at a short packet: a
                 * shorter block that fills its last packet needs an empty one. */
                if (n < sizeof block && !(n % 512)) {
                    w = libusb_bulk_transfer(h, 0x01, block, 0, &xfer, 5000);
                    if (w) { fprintf(stderr, "\nbulk end packet failed (%d)\n", w); rc = w; break; }
                }
            }
            for (size_t at = 0; !bulk && at < n && rc >= 0; at += 4096) {
                uint16_t len = n - at < 4096 ? (uint16_t)(n - at) : 4096;
                int w = libusb_control_transfer(h, 0x40, 0x4a, (uint16_t)at, (uint16_t)(at >> 16), block + at, len, 3000);
                if (w != len) rc = w < 0 ? w : LIBUSB_ERROR_IO;
            }
            if (rc < 0) break;
            if (libusb_control_transfer(h, 0xc0, 0x48, 0, 0, state, 12, 3000) != 12) { rc = LIBUSB_ERROR_IO; break; }
            uint32_t serial, done, result, fields[2] = {(uint32_t)total, (uint32_t)n};
            memcpy(&serial, state, 4);
            serial++;
            unsigned char commit[208] = {0};
            memcpy(commit, fields, 8);
            memcpy(commit + 8, full, (size_t)fl);
            int w = libusb_control_transfer(h, 0x40, 0x49, 0, 0, commit, (uint16_t)(8 + fl), 3000);
            if (w != 8 + fl) { rc = w < 0 ? w : LIBUSB_ERROR_IO; break; }
            for (int tries = 0;; tries++) {
                if (libusb_control_transfer(h, 0xc0, 0x48, 0, 0, state, 12, 3000) == 12) {
                    memcpy(&done, state + 4, 4);
                    memcpy(&result, state + 8, 4);
                    if (done == serial) { if (result) { fprintf(stderr, "\nThe Open Runtime refused the block at %zu\n", total); rc = LIBUSB_ERROR_IO; } break; }
                }
                if (tries > 30000) { fprintf(stderr, "\nThe Open Runtime did not take the block at %zu\n", total); rc = LIBUSB_ERROR_TIMEOUT; break; }
                usleep(1000);
            }
            if (rc < 0 || !n) break;
            total += n;
            fprintf(stderr, "\r%zu KiB", total >> 10);
        }
        clock_gettime(CLOCK_MONOTONIC, &t1);
        double secs = (double)(t1.tv_sec - t0.tv_sec) + (double)(t1.tv_nsec - t0.tv_nsec) / 1e9;
        if (rc >= 0) printf("\nInstalled bundle /apps/%.*s (%zu bytes in %.1f s, %.2f MB/s).\n",
                            colon ? (int)(colon - spec) : (int)strlen(spec), spec, total, secs, secs > 0 ? total / secs / 1e6 : 0);
        if (bulk) libusb_release_interface(h, 0);
    } else if (strcmp(cmd, "reboot-bootloader") == 0) {
        rc = libusb_control_transfer(h, 0x40, 0x5e, 0, 0, NULL, 0, 500);
        if (rc == 0) fprintf(stderr, "Sent reboot-bootloader (0x5e)\n");
    } else if (strcmp(cmd, "reboot") == 0) {
        rc = libusb_control_transfer(h, 0x40, 0x5f, 0, 0, NULL, 0, 500);
        if (rc == 0) fprintf(stderr, "Sent reboot (0x5f)\n");
    } else {
        rc = LIBUSB_ERROR_INVALID_PARAM;
        fprintf(stderr, "Usage: %s [status|log|all|touch X Y DOWN|bundle-push=NAME[:TITLE] < FILE|mic-record|mic-stop|mic-play|reboot-bootloader|reboot]\n", argv[0]);
    }

    if (rc < 0) fprintf(stderr, "%s: %s\n", cmd, libusb_error_name(rc));
    libusb_close(h);
    libusb_exit(ctx);
    return rc < 0 ? 1 : 0;
}
