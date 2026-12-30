/* Bounded Qualcomm SSC (SNS client) QMI + Protobuf wire codec for fogona ADSP.
 *
 * Freestanding: <stddef.h> and <stdint.h> only; no libc and no floating point. */
#ifndef FOGONA_SSC_WIRE_H
#define FOGONA_SSC_WIRE_H

#include <stddef.h>
#include <stdint.h>

#define SSC_LOOKUP_SUID_LOW  0xababababababababull
#define SSC_LOOKUP_SUID_HIGH 0xababababababababull
#define SSC_MSGID_SUID_REQ            512u
#define SSC_MSGID_SUID_EVENT          768u
#define SSC_MSGID_SUID_DISCOVERY_DONE 769u
#define SSC_MSGID_ATTR_REQ            1u
#define SSC_MSGID_CLIENT_DISABLE      10u  /* sns_client.proto: this client's stream ends */
#define SSC_MSGID_ATTR_EVENT          128u
#define SSC_MSGID_STD_SENSOR_CONFIG   513u
#define SSC_MSGID_STD_SENSOR_EVENT    1025u

#define SNS_QMI_SVC_ID       400u
#define SNS_QMI_MSG_CLIENT   0x0020u
#define SNS_QMI_MSG_REPORT   0x0021u
#define SNS_QMI_MSG_JUMBO    0x0022u

#define SSC_REPORT_MAX       4096u
#define SSC_ACCEL_MAX_UM_S2  156906400

enum ssc_status {
    SSC_OK = 0,
    SSC_E_ARG = -1,
    SSC_E_MALFORMED = -2,
    SSC_E_TOOBIG = -3,
    SSC_E_WRONG_SUID = -4,
    SSC_E_CONTROL = -5,
    SSC_E_WRONG_EVENT = -6,
    SSC_E_COUNT = -7,
    SSC_E_DATATYPE = -8,
    SSC_E_ABSENT = -9,
    SSC_E_REPLAY = -10,
    SSC_E_STALE = -11,
    SSC_E_RANGE = -12,
    SSC_E_STATUS = -13,
    SSC_E_SPACE = -14
};

struct ssc_suid {
    uint64_t low, high;
};

struct ssc_accel_binding {
    struct ssc_suid suid;
    uint64_t last_timestamp, max_age;
    uint32_t bound, accepted, refused;
};

struct ssc_accel_sample {
    int32_t xyz_um_s2[3];
    uint32_t status;
    uint64_t timestamp;
};

int ssc_encode_suid_lookup_req(uint8_t *out, size_t cap, size_t *len,
                               const char *data_type, size_t data_type_len, int default_only);
int ssc_encode_stream_off_req(uint8_t *out, size_t cap, size_t *len,
                              const struct ssc_suid *suid);
int ssc_encode_accel_stream_req(uint8_t *out, size_t cap, size_t *len,
                                const struct ssc_suid *suid, uint32_t sample_rate_f32_bits);

int ssc_decode_suid_event(const uint8_t *p, size_t n, const char *data_type,
                          size_t data_type_len, struct ssc_suid *out);
int ssc_decode_attr_name(const uint8_t *p, size_t n, char *name_out, size_t name_cap);

int ssc_accel_bind(struct ssc_accel_binding *b, const struct ssc_suid *suid, uint64_t max_age);
int ssc_decode_accel_event(struct ssc_accel_binding *b, const uint8_t *p, size_t n,
                           uint64_t now, struct ssc_accel_sample *out);
int ssc_decode_accel_events(struct ssc_accel_binding *b, const uint8_t *p, size_t n,
                            uint64_t now, struct ssc_accel_sample *out, unsigned *data_events);

int ssc_f32_to_um(uint32_t bits, int32_t *out);

/* QMI SNS_CLIENT_SVC_V01 framing over QRTR. */
size_t sns_qmi_encode_client_req(uint8_t *out, size_t cap, uint16_t txn_id,
                                 const uint8_t *pb, size_t pb_len);
int sns_qmi_decode_resp(const uint8_t *pkt, size_t len, uint16_t *txn_id,
                        uint16_t *qmi_err, uint32_t *sns_result, uint64_t *client_id);
int sns_qmi_decode_ind(const uint8_t *pkt, size_t len, uint16_t *msg_id,
                       uint64_t *client_id, const uint8_t **pb_out, size_t *pb_len);

#endif
