// Read the VioletOS EP0 telemetry snapshot on a directly connected handset.
#include <libusb.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static uint32_t word(const unsigned char *p) {
  return (uint32_t)p[0] | (uint32_t)p[1] << 8 | (uint32_t)p[2] << 16 |
         (uint32_t)p[3] << 24;
}
// VIOLET_USB_PORT=BUS-PORT.PORT... picks one handset when several are attached
// (moto-debug lists them with VIOLET_USB_PORT=list); unset, any handset is used.
static void usb_port(libusb_device *dev, char *out, size_t size) {
  uint8_t ports[8];
  int n = libusb_get_port_numbers(dev, ports, 8);
  int at = snprintf(out, size, "%u", libusb_get_bus_number(dev));
  for (int i = 0; i < n && at > 0 && (size_t)at < size; i++)
    at += snprintf(out + at, size - at, i ? ".%u" : "-%u", ports[i]);
}
static int usb_port_wanted(libusb_device *dev) {
  const char *want = getenv("VIOLET_USB_PORT");
  if (!want || !*want || !strcmp(want, "list"))
    return 1;
  char path[64];
  usb_port(dev, path, sizeof path);
  return !strcmp(path, want);
}
int main(void) {
  libusb_context *ctx = NULL;
  int rc = libusb_init(&ctx);
  if (rc < 0) {
    fprintf(stderr, "%s\n", libusb_error_name(rc));
    return 1;
  }
  libusb_device **list = NULL;
  ssize_t n = libusb_get_device_list(ctx, &list);
  int found = 0;
  for (ssize_t i = 0; i < n; i++) {
    struct libusb_device_descriptor d;
    if (libusb_get_device_descriptor(list[i], &d) || d.idVendor != 0x1209 ||
        d.idProduct != 1 || !usb_port_wanted(list[i]))
      continue;
    const char *mode = getenv("VIOLET_USB_PORT");
    if (mode && !strcmp(mode, "list")) {
      char path[64];
      usb_port(list[i], path, sizeof path);
      printf("%s\n", path);
      found = 1;
      continue;
    }
    libusb_device_handle *h;
    rc = libusb_open(list[i], &h);
    if (rc < 0) {
      fprintf(stderr, "%s\n", libusb_error_name(rc));
      continue;
    }
    unsigned char name[128], b[32];
    if (libusb_get_string_descriptor_ascii(h, d.iProduct, name, sizeof name) >
            0 &&
        !strcmp((char *)name, "VioletOS Diagnostics")) {
      rc = libusb_control_transfer(h, 0xc0, 0x51, 0, 0, b, sizeof b, 1000);
      if (rc == sizeof b && !memcmp(b, "VDB1", 4)) {
        printf("{\"counter_ms\":%u,\"battery_mv\":%u,\"wifi_ack_primary\":%u,"
               "\"wifi_ack_secondary\":%u,\"firmware_check\":%u,"
               "\"probe_status\":%u,\"probe_ack\":%u",
               word(b + 4), word(b + 8), word(b + 12), word(b + 16),
               word(b + 20), word(b + 24), word(b + 28));
        unsigned char rt[60];
        int count =
            libusb_control_transfer(h, 0xc0, 0x52, 0, 0, rt, sizeof rt, 1000);
        if (count == sizeof rt) {
          printf(",\"generation\":%u,\"focus_id\":%u,\"last_fault_id\":%u,"
                 "\"runtime_ready\":%u,\"disk_ready\":%u,\"startup_status\":\"",
                 word(rt), word(rt + 4), word(rt + 8), word(rt + 12),
                 word(rt + 16));
          for (unsigned j = 20; j < sizeof rt && rt[j]; j++) {
            unsigned char c = rt[j];
            if (c == '"' || c == '\\')
              putchar('\\');
            if (c >= 32 && c < 127)
              putchar(c);
          }
          putchar('"');
        }
        unsigned char history[8];
        int history_len = libusb_control_transfer(h, 0xc0, 0x56, 0, 0, history, sizeof history, 1000);
        if (history_len == sizeof history && !memcmp(history, "VBH1", 4))
          printf(",\"previous_boot_stage\":%u", word(history + 4));
        // Newer images: word size, the AArch64 loader's entry level, the last fault.
        unsigned char arch[56];
        int arch_len = libusb_control_transfer(h, 0xc0, 0x59, 0, 0, arch, sizeof arch, 1000);
        if ((arch_len == 52 || arch_len == sizeof arch) && !memcmp(arch, "VAR1", 4)) {
          printf(",\"word_bits\":%u,\"entry_el\":%u", word(arch + 4),
                 (word(arch + 8) >> 16) == 0x454c ? word(arch + 8) & 0xff : 0);
          printf(",\"last_fault\":[%u,%u,%u,%u,%u,%u]", word(arch + 12), word(arch + 16), word(arch + 20),
                 word(arch + 24), word(arch + 28), word(arch + 32));
          // The AArch64 loader's verified boot: the system version it accepted.
          if (arch_len == sizeof arch && (word(arch + 52) >> 16) == 0x5642)
            printf(",\"verified_boot_version\":%u", word(arch + 52) & 0xffff);
          else if (arch_len == sizeof arch)
            printf(",\"verified_boot_version\":0");
          if (arch[36]) {
            printf(",\"boot_disk\":\"");
            for (unsigned j = 36; j < 52 && arch[j]; j++)
              putchar(arch[j] >= 32 && arch[j] < 127 && arch[j] != '"' && arch[j] != '\\' ? arch[j] : '?');
            putchar('"');
          }
        }
        // The AArch64 handset's boot-slot mark (supervisor.c mark_running_slot).
        unsigned char mark[64];
        int mark_len = libusb_control_transfer(h, 0xc0, 0x5a, 0, 0, mark, sizeof mark, 1000);
        if (mark_len == sizeof mark && !memcmp(mark, "VSL1", 4)) {
          unsigned sl = word(mark + 4);
          printf(",\"slot_mark\":{\"running_slot\":\"%s\",\"status\":%u,\"attempts\":%u,"
                 "\"wrote\":%u,\"slot\":%u,\"record_before\":\"",
                 (sl >> 16) != 0x534c ? "unknown" : (sl & 0xffff) == 1 ? "_a" : (sl & 0xffff) == 2 ? "_b" : "?",
                 word(mark + 8), word(mark + 12), word(mark + 16), word(mark + 20));
          for (unsigned j = 24; j < 56; j++) printf("%02x", mark[j]);
          printf("\",\"slots_after\":\"");
          for (unsigned j = 56; j < 64; j++) printf("%02x", mark[j]);
          printf("\"}");
        }
        // The AArch64 loader's cores: CPU_ON answers, which came up, their steps (core n at n;
        // four bits each: a probe image's larger steps are in smp_notes).
        unsigned char cores[60];
        int cores_len = libusb_control_transfer(h, 0xc0, 0x5b, 0, 0, cores, sizeof cores, 1000);
        if (cores_len == sizeof cores && !memcmp(cores, "VCO1", 4)) {
          printf(",\"cores\":{\"cpu_on\":[");
          for (unsigned n = 0; n < 8; n++) printf("%s%d", n ? "," : "", (int)word(cores + 4 + 4 * n));
          printf("],\"up\":[");
          for (unsigned n = 0; n < 8; n++) printf("%s%u", n ? "," : "", (word(cores + 36) >> n) & 1);
          printf("],\"mmu\":[");
          for (unsigned n = 0; n < 8; n++) printf("%s%u", n ? "," : "", (word(cores + 36) >> (8 + n)) & 1);
          printf("],\"step\":[");
          for (unsigned n = 0; n < 8; n++) printf("%s%u", n ? "," : "", (word(cores + 40) >> (4 * n)) & 15);
          printf("],\"exception\":[");
          for (unsigned n = 0; n < 8; n++) printf("%s%u", n ? "," : "", cores[44 + 2 * n] | cores[45 + 2 * n] << 8);
          printf("]}");
        }
        // The SMP notes, raw (request 0x5c, ten pages of fourteen words): sixteen
        // blocks of eight words, core n at n (boot/loader/loader64.S SMP_NOTES).
        unsigned char raw[60];
        int raw_len = libusb_control_transfer(h, 0xc0, 0x5c, 0, 0, raw, sizeof raw, 1000);
        if (raw_len == sizeof raw && !memcmp(raw, "VCR", 3)) {
          printf(",\"smp_notes\":[");
          for (unsigned page = 0, n = 0; page < 10; page++) {
            if (page && (libusb_control_transfer(h, 0xc0, 0x5c, 0, page, raw, sizeof raw, 1000) != sizeof raw ||
                         memcmp(raw, "VCR", 3)))
              break;
            for (unsigned i = 0; i < 14 && n < 128; i++, n++) printf("%s\"%08x\"", n ? "," : "", word(raw + 4 + 4 * i));
          }
          printf("]");
        }
        // The live memory reservations (request 0x5d, ten pages of fourteen
        // words): "RSV1", the count, then base, size and a four-byte name each.
        unsigned rsv[140] = {0}, rsv_n = 0;
        for (unsigned page = 0; page < 10; page++) {
          if (libusb_control_transfer(h, 0xc0, 0x5d, 0, page, raw, sizeof raw, 1000) != sizeof raw ||
              memcmp(raw, "VRS", 3))
            break;
          for (unsigned i = 0; i < 14; i++) rsv[rsv_n++] = word(raw + 4 + 4 * i);
        }
        if (rsv_n >= 2 && rsv[0] == 0x31565352u) {
          printf(",\"reservations\":{\"count\":%u,\"list\":[", rsv[1]);
          for (unsigned r = 0; r < rsv[1] && r < 42 && 4 + 3 * r < rsv_n; r++) {
            char name[5] = {0};
            for (unsigned b = 0; b < 4; b++) {
              char c = (char)(rsv[4 + 3 * r] >> (8 * b));
              name[b] = c >= 32 && c < 127 && c != '"' && c != '\\' ? c : (c ? '?' : 0);
            }
            printf("%s[\"%08x\",\"%08x\",\"%s\"]", r ? "," : "", rsv[2 + 3 * r], rsv[3 + 3 * r], name);
          }
          printf("]}");
        }
        unsigned char radio[52];
        count = libusb_control_transfer(h, 0xc0, 0x53, 0, 0, radio,
                                        sizeof radio, 1000);
        if ((count == 20 && !memcmp(radio, "VRD1", 4)) ||
            (count == sizeof radio && !memcmp(radio, "VRD2", 4))) {
          printf(",\"firmware_bytes_staged\":%u,\"chip_id\":%u,\"clock_"
                 "status\":%u,\"rail_ack\":%u",
                 word(radio + 4), word(radio + 8), word(radio + 12),
                 word(radio + 16));
          if (count == sizeof radio)
            printf(",\"rom_mailbox\":%u,\"memory_policy\":%u,\"scan_stage\":%u,"
                   "\"scan_result\":%u,\"beacons_or_responses\":%u,\"channels_"
                   "completed\":%u,\"rf_profile\":%u,\"radio_cleanup\":%u",
                   word(radio + 20), word(radio + 24), word(radio + 28),
                   word(radio + 32), word(radio + 36), word(radio + 40),
                   word(radio + 44), word(radio + 48));
        }
        if (count == sizeof radio && !memcmp(radio, "VRD2", 4)) {
          unsigned char hw[64];
          int got =
              libusb_control_transfer(h, 0xc0, 0x55, 0, 0, hw, sizeof hw, 1000);
          const char *fields[] = {"initial_domain_control",
                                  "initial_spm_config",
                                  "initial_power_ack_a",
                                  "initial_power_ack_b",
                                  "initial_bus_protection",
                                  "connectivity_hw_version",
                                  "connectivity_fw_version",
                                  "wmt_command",
                                  "wmt_reply_header",
                                  "wmt_reply_status",
                                  "dma_tx",
                                  "dma_control",
                                  "dma_device_index",
                                  "wlan_event",
                                  "wlan_result"};
          if (got == sizeof hw && !memcmp(hw, "VRG1", 4))
            for (unsigned j = 0; j < 15; j++)
              printf(",\"%s\":%u", fields[j], word(hw + 4 + 4 * j));
        }
        if (count == sizeof radio && !memcmp(radio, "VRD2", 4) &&
            word(radio + 32) == 43) {
          unsigned char name[37];
          int got = libusb_control_transfer(h, 0xc0, 0x54, 0, 0, name,
                                            sizeof name, 1000);
          if (got == sizeof name && !memcmp(name, "VSN1", 4) && name[4] <= 32) {
            printf(",\"first_ssid\":\"");
            for (unsigned j = 5; j < 5u + name[4]; j++) {
              unsigned c = name[j];
              if (c == '"' || c == 92)
                putchar(92);
              putchar(c >= 32 && c < 127 ? (int)c : '?');
            }
            putchar('"');
          }
        }
        if (count == sizeof radio) {
          unsigned char mpu[40];
          int n = libusb_control_transfer(h, 0xc0, 0x57, 0, 0, mpu, sizeof mpu, 1000);
          if ((n == sizeof mpu || n == 36) && !memcmp(mpu, "MPU1", 4)) {
            if (n == sizeof mpu)
              printf(",\"wifi_memory_checks\":%u", word(mpu + 36));
            for (unsigned i=0; i<2; ++i) {
              const unsigned char *r = mpu + 4 + i*16;
              printf(",\"mpu_region_%u\":{\"start_page\":%u,\"end_page\":%u,"
                     "\"permissions_low\":%u,\"permissions_high\":%u}",
                     i ? 29 : 25, word(r), word(r+4), word(r+8), word(r+12));
            }
          }
        }
        puts("}");
        found++;
      } else {
        fprintf(stderr, "Invalid USB status reply (%d)\n", rc);
      }
    }
    libusb_close(h);
  }
  if (!found)
    fprintf(stderr, "No VioletOS diagnostic device responded.\n");
  if (list)
    libusb_free_device_list(list, 1);
  libusb_exit(ctx);
  return found ? 0 : 1;
}
