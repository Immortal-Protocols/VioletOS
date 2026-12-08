/* Host USB diagnostics tool for VioletOS on Moto G Play 2024 (fogona, 1209:0001).
 * Build: cc -O2 fogona_host.c $(pkg-config --cflags --libs libusb-1.0) -o fogona-host
 *
 * Multi-handset targeting:
 *   Pass `--location 0x04100000` (or env FOGONA_LOCATION=0x04100000) to select a
 *   specific attached handset by macOS IOKit locationID (`bus<<24 | p0<<20 | p1<<16 ...`).
 *   Use `fogona-host list` to print all attached VioletOS Fogona units and their locationIDs.
 *   If >1 VioletOS Fogona units are connected without `--location`, refuses to proceed.
 */
#include <libusb.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static uint32_t device_location_id(libusb_device *dev, char *path_out, size_t path_cap) {
    uint8_t bus = libusb_get_bus_number(dev);
    uint8_t ports[7] = {0};
    int n = libusb_get_port_numbers(dev, ports, (int)sizeof(ports));
    uint32_t loc = ((uint32_t)bus) << 24;
    int pos = snprintf(path_out, path_cap, "%u", (unsigned)bus);
    for (int i = 0; i < n && i < 6; i++) {
        loc |= ((uint32_t)(ports[i] & 0x0fu)) << (20 - i * 4);
        if (pos > 0 && (size_t)pos < path_cap) {
            pos += snprintf(path_out + pos, path_cap - (size_t)pos, "%c%u", i == 0 ? '-' : '.', (unsigned)ports[i]);
        }
    }
    return loc;
}

static int is_violet_fogona(libusb_device *dev, libusb_device_handle **out_handle) {
    struct libusb_device_descriptor d;
    if (libusb_get_device_descriptor(dev, &d) != 0) return 0;
    if (d.idVendor != 0x1209 || d.idProduct != 0x0001) return 0;
    libusb_device_handle *h = NULL;
    if (libusb_open(dev, &h) != 0) return 0;
    unsigned char prod[128] = {0};
    int nprod = libusb_get_string_descriptor_ascii(h, d.iProduct, prod, sizeof(prod));
#ifdef FOGONA_RESET_PRODUCT
    const char product[] = FOGONA_RESET_PRODUCT;
#else
    const char product[] = "VioletOS Fogona";
#endif
    if (nprod == (int)sizeof(product) - 1 && memcmp(prod, product, (size_t)nprod) == 0) {
        if (out_handle) *out_handle = h;
        else libusb_close(h);
        return 1;
    }
    libusb_close(h);
    return 0;
}

static int valid_data_relpath(const char *rel) {
    if (!strcmp(rel, ".publish-code") || !strcmp(rel, ".publish-key")) return 1;
    if (!rel[0] || rel[0] == '/' || rel[0] == '.') return 0;
    const char *p = rel;
    while (*p) {
        const char *slash = strchr(p, '/');
        size_t seg_len = slash ? (size_t)(slash - p) : strlen(p);
        if (seg_len == 0 || (seg_len == 1 && p[0] == '.') ||
            (seg_len == 2 && p[0] == '.' && p[1] == '.')) return 0;
        if (!slash) break;
        p = slash + 1;
        if (!*p) return 0;
    }
    return 1;
}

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
    int has_loc = 0;
    uint32_t want_loc = 0;
    const char *env_loc = getenv("FOGONA_LOCATION");
    if (env_loc && env_loc[0]) {
        want_loc = (uint32_t)strtoul(env_loc, NULL, 0);
        has_loc = 1;
    }

    int argi = 1;
    while (argi < argc) {
        if (strcmp(argv[argi], "--location") == 0 && argi + 1 < argc) {
            want_loc = (uint32_t)strtoul(argv[argi + 1], NULL, 0);
            has_loc = 1;
            argi += 2;
        } else if (strncmp(argv[argi], "--location=", 11) == 0) {
            want_loc = (uint32_t)strtoul(argv[argi] + 11, NULL, 0);
            has_loc = 1;
            argi += 1;
        } else {
            break;
        }
    }

    const char *cmd = argi < argc ? argv[argi] : "status";
    libusb_context *ctx = NULL;
    if (libusb_init(&ctx) < 0) return 1;

    if (strcmp(cmd, "list") == 0) {
        libusb_device **list = NULL;
        ssize_t n = libusb_get_device_list(ctx, &list);
        int found = 0;
        for (ssize_t i = 0; i < n; i++) {
            if (is_violet_fogona(list[i], NULL)) {
                char path[64] = {0};
                uint32_t loc = device_location_id(list[i], path, sizeof(path));
                printf("VioletOS Fogona location=0x%08x (%u) port=%s\n", loc, loc, path);
                found++;
            }
        }
        libusb_free_device_list(list, 1);
        libusb_exit(ctx);
        return found > 0 ? 0 : 2;
    }

    libusb_device_handle *h = NULL;
    int ambiguous = 0;
    for (int attempt = 0; attempt < 300 && !h && !ambiguous; attempt++) {
        libusb_device **list = NULL;
        ssize_t n = libusb_get_device_list(ctx, &list);
        int matches = 0;
        libusb_device_handle *cand = NULL;
        uint32_t cand_loc = 0;
        char cand_path[64] = {0};

        for (ssize_t i = 0; i < n; i++) {
            char path[64] = {0};
            uint32_t loc = device_location_id(list[i], path, sizeof(path));
            if (has_loc && loc != want_loc) continue;
            libusb_device_handle *tmp = NULL;
            if (is_violet_fogona(list[i], &tmp)) {
                matches++;
                if (matches == 1) {
                    cand = tmp;
                    cand_loc = loc;
                    snprintf(cand_path, sizeof(cand_path), "%s", path);
                } else {
                    if (matches == 2) {
                        fprintf(stderr, "Multiple VioletOS Fogona devices connected; pass --location <hex>:\n");
                        fprintf(stderr, "  location=0x%08x port=%s\n", cand_loc, cand_path);
                    }
                    fprintf(stderr, "  location=0x%08x port=%s\n", loc, path);
                    libusb_close(tmp);
                }
            }
        }
        libusb_free_device_list(list, 1);

        if (matches == 1) {
            h = cand;
            fprintf(stderr, "Connected: 'VioletOS Fogona' (1209:0001, location=0x%08x, port=%s)\n",
                    cand_loc, cand_path);
        } else if (matches > 1) {
            if (cand) libusb_close(cand);
            ambiguous = 1;
        } else {
            usleep(100000);
        }
    }

    if (ambiguous) {
        libusb_exit(ctx);
        return 3;
    }
    if (!h) {
        if (has_loc) {
            fprintf(stderr, "Timed out waiting for VioletOS fogona at location=0x%08x\n", want_loc);
        } else {
            fprintf(stderr, "Timed out waiting for VioletOS fogona (1209:0001)\n");
        }
        libusb_exit(ctx);
        return 2;
    }

    int rc = 0;
    if (strcmp(cmd, "wifi-health") == 0) {
        rc = dump_req(h, 0x57);
    } else if (strcmp(cmd, "status") == 0) {
        rc = dump_req(h, 0x51);
    } else if (strcmp(cmd, "log") == 0) {
        rc = dump_req(h, 0x52);
    } else if (strcmp(cmd, "all") == 0) {
        rc = dump_req(h, 0x51);
        if (rc == 0) {
            printf("\n=== Kernel/Loader Log ===\n");
            rc = dump_req(h, 0x52);
        }
    } else if (strcmp(cmd, "touch") == 0 && argi + 3 < argc) {
        uint16_t x = (uint16_t)atoi(argv[argi + 1]);
        uint16_t y = (uint16_t)atoi(argv[argi + 2]);
        uint16_t down = (uint16_t)(atoi(argv[argi + 3]) ? 1 : 0);
        rc = libusb_control_transfer(h, 0x40, 0x54, (uint16_t)((x & 0x7fff) | (down << 15)), y, NULL, 0, 1000);
        if (rc == 0) fprintf(stderr, "Injected touch (%u, %u, down=%u)\n", x, y, down);
    } else if (!strcmp(cmd, "route-speaker") || !strcmp(cmd, "route-auto")) {
        rc = libusb_control_transfer(h, 0x40, 0x4e, !strcmp(cmd, "route-speaker"), 0x0400, NULL, 0, 1000);
    } else if (!strcmp(cmd, "mic-record") || !strcmp(cmd, "mic-stop") || !strcmp(cmd, "mic-play")) {
        uint16_t op = !strcmp(cmd, "mic-play") ? 0x0700 : 0x0600;
        uint16_t arg = !strcmp(cmd, "mic-record") ? 2 : 0;
        rc = libusb_control_transfer(h, 0x40, 0x4e, arg, op, NULL, 0, 1000);
    } else if (strcmp(cmd, "fp") == 0 && argi + 1 < argc) {
        const char *sub = argv[argi + 1];
        uint16_t op = 0, arg = 0;
        if (!strcmp(sub, "wakeup")) op = 1;
        else if (!strcmp(sub, "enrol")) op = 2;
        else if (!strcmp(sub, "cancel")) op = 3;
        else if (!strcmp(sub, "identify")) op = 4;
        else if (!strcmp(sub, "stop")) op = 5;
        else if (!strcmp(sub, "delete") && argi + 2 < argc) { op = 6; arg = (uint16_t)strtoul(argv[argi + 2], NULL, 0); }
        else if (!strcmp(sub, "clear")) op = 7;
        else if (!strcmp(sub, "sleep")) op = 8;
        else if (!strcmp(sub, "ids")) op = 9;
        if (op == 0) {
            rc = LIBUSB_ERROR_INVALID_PARAM;
            fprintf(stderr, "Usage: %s [--location HEX] fp [wakeup|enrol|cancel|identify|stop|delete ID|clear|sleep|ids]\n", argv[0]);
        } else {
            rc = libusb_control_transfer(h, 0x40, 0x56, op, arg, NULL, 0, 1000);
            if (rc == 0) fprintf(stderr, "Sent fp cmd=%s (op=%u arg=%u)\n", sub, op, arg);
        }
    } else if (strcmp(cmd, "screenshot") == 0 && argi + 1 < argc) {
        FILE *f = fopen(argv[argi + 1], "wb");
        if (!f) { perror(argv[argi + 1]); rc = -1; }
        else {
            fprintf(f, "P6\n360 800\n255\n");
            unsigned char row[1080];
            for (uint16_t y = 0; y < 1600; y += 2) {
                int got = libusb_control_transfer(h, 0xc0, 0x55, y, 0, row, sizeof(row), 1000);
                if (got != (int)sizeof(row)) { rc = got < 0 ? got : LIBUSB_ERROR_IO; break; }
                fwrite(row, 1, sizeof(row), f);
            }
            fclose(f);
            if (rc == 0) fprintf(stderr, "Saved 360x800 screenshot to %s\n", argv[argi + 1]);
        }
    } else if (!strncmp(cmd, "bundle-push=", 12) || !strncmp(cmd, "data-push=", 10)) {
        /* bundle-push=NAME[:TITLE] < FILE.vbdl or data-push=RELPATH < FILE, as
         * moto-package's: each 64 KiB block as one bulk transfer on EP1 OUT
         * after 0x4b (or, on an image without the endpoint, as 4 KiB control
         * writes, 0x4a), then a commit (0x49) the Open Runtime acknowledges
         * (0x48); an empty block ends it. */
        const int is_data = !strncmp(cmd, "data-push=", 10);
        const char *spec = is_data ? cmd + 10 : cmd + 12, *colon = strchr(spec, ':');
        const int provisioning = is_data && (!strcmp(spec, ".publish-code") || !strcmp(spec, ".publish-key"));
        char full[192];
        int fl = is_data ? snprintf(full, sizeof full, "data/%s", spec)
                       : colon ? snprintf(full, sizeof full, "bundle/%.*s\t%s", (int)(colon - spec), spec, colon + 1)
                       : snprintf(full, sizeof full, "bundle/%s", spec);
        if ((is_data && (!valid_data_relpath(spec) || fl < 6)) || (!is_data && fl < 8) || fl >= (int)sizeof full) {
            fprintf(stderr, "%s\n", is_data ? "data-push=RELPATH < FILE (no leading / or ..)" : "bundle-push=NAME[:TITLE] < FILE.vbdl");
            rc = LIBUSB_ERROR_INVALID_PARAM;
        }
        static unsigned char block[65536];
        size_t total = 0;
        unsigned char state[12];
        int bulk = 0, active = 0;
        struct libusb_config_descriptor *cfg = NULL;
        /* macOS leaves a vendor-class device unconfigured: select the
         * configuration, which also starts the handset's bulk endpoint. */
        if (rc >= 0) {
            if (libusb_get_configuration(h, &active) == 0 && active != 1) libusb_set_configuration(h, 1);
            if (libusb_get_active_config_descriptor(libusb_get_device(h), &cfg) == 0) {
                const struct libusb_interface_descriptor *id = cfg->bNumInterfaces ? &cfg->interface[0].altsetting[0] : NULL;
                for (int e = 0; id && e < id->bNumEndpoints; e++)
                    if (id->endpoint[e].bEndpointAddress == 0x01 && (id->endpoint[e].bmAttributes & 3) == 2)
                        bulk = libusb_claim_interface(h, 0) == 0;
                libusb_free_config_descriptor(cfg);
            }
            fprintf(stderr, "Sending over %s transfers\n", bulk ? "bulk" : "control");
        }
        struct timespec t0, t1;
        clock_gettime(CLOCK_MONOTONIC, &t0);
        while (rc >= 0) {
            size_t n = 0, got;
            while (n < sizeof block && (got = fread(block + n, 1, sizeof block - n, stdin)) > 0) n += got;
            if (!n && !total) { fprintf(stderr, "%s: empty input\n", is_data ? "data-push" : "bundle-push"); rc = LIBUSB_ERROR_INVALID_PARAM; break; }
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
        if (rc >= 0 && provisioning) puts("Phone publishing code committed.");
        else if (rc >= 0 && is_data) printf("\nSaved /%s (%zu bytes in %.1f s, %.2f MB/s).\n",
                            full, total, secs, secs > 0 ? total / secs / 1e6 : 0);
        else if (rc >= 0) printf("\nInstalled bundle /apps/%.*s (%zu bytes in %.1f s, %.2f MB/s).\n",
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
        fprintf(stderr, "Usage: %s [--location HEX] [list|status|wifi-health|log|all|touch X Y DOWN|fp ...|screenshot OUT|bundle-push=NAME[:TITLE] < FILE|data-push=RELPATH < FILE|mic-record|mic-stop|mic-play|reboot-bootloader|reboot]\n", argv[0]);
    }

    if (rc < 0) fprintf(stderr, "%s: %s\n", cmd, libusb_error_name(rc));
    libusb_close(h);
    libusb_exit(ctx);
    return rc < 0 ? 1 : 0;
}
