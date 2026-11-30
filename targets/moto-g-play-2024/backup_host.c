// Stream the read-only recovery image's one logical partition to stdout.
#include <libusb.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

int main(int argc, char **argv) {
    int reboot = argc == 2 && strcmp(argv[1],"reboot")==0;
    if (argc != 1 && !reboot) { fputs("usage: backup-host [reboot]\n", stderr); return 2; }
    if (!reboot && isatty(STDOUT_FILENO)) { fputs("Redirect stdout to a private backup file.\n",stderr); return 2; }
    libusb_context *ctx;
    if (libusb_init(&ctx) < 0) return 1;
    libusb_device_handle *h = NULL;
    for (int tries=0; tries<300 && !h; tries++) {
        libusb_device **list;
        ssize_t n = libusb_get_device_list(ctx,&list);
        if (n < 0) break;
        for (ssize_t i=0; i<n; i++) {
            struct libusb_device_descriptor d;
            if (libusb_get_device_descriptor(list[i],&d) || d.idVendor!=0x1209 || d.idProduct!=1) continue;
            if (libusb_open(list[i],&h)) continue;
            unsigned char name[64] = {0};
            if (libusb_get_string_descriptor_ascii(h,d.iProduct,name,sizeof(name))>0 &&
                !strcmp((char *)name,"VioletOS Fogona Backup")) break;
            libusb_close(h); h=NULL;
        }
        libusb_free_device_list(list,1);
        if (!h) usleep(100000);
    }
    if (!h) { fputs("Backup image unavailable\n",stderr); return 1; }
    if (reboot) {
        int rc = libusb_control_transfer(h,0x40,0x5f,0,0,NULL,0,1000);
        libusb_close(h); libusb_exit(ctx);
        return rc < 0;
    }
    unsigned char data[4096];
    unsigned block = 0;
    for (; block < 500u*256; block++) {
        int n = libusb_control_transfer(h,0xc0,0x60,block&0xffff,block>>16,data,sizeof(data),5000);
        if (n != sizeof(data) || fwrite(data,1,sizeof(data),stdout)!=sizeof(data)) {
            fprintf(stderr,"Backup stopped at block %u (USB %d)\n",block,n); break;
        }
        if (block && block % 8192 == 0) fprintf(stderr,"%u MiB read\n",block/256);
    }
    libusb_close(h); libusb_exit(ctx);
    return block==500u*256 && !fflush(stdout) ? 0 : 1;
}
