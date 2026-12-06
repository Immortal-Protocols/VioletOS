/* Compile and run on a host: clang -std=c11 test_location.c -o test_location. */
#include <assert.h>
#include <string.h>
#include "qmi_location.h"

int main(void)
{
    uint8_t request[32], out[16];
    loc.port = 7;
    assert(loc_query(41, out, 1, 100) == 0);
    assert(loc_request(request, 2) == 18 && request[3] == LOC_REGISTER);
    loc_sent(request, 2, 100);
    uint8_t reply[] = {2,1,0,LOC_REGISTER,0,7,0, 2,4,0,0,0,0,0};
    loc_receive(reply, sizeof(reply), 3);
    assert(loc.registered && !loc.waiting);
    assert(loc_request(request,4) == 25 && request[3] == LOC_START);
    loc_sent(request,4,100);
    uint8_t fix[] = {4,0,0,LOC_POSITION,0,33,0,1,4,0,0,0,0,0, 2,1,0,1,
                     0x10,8,0,0,0,0,0,0,0,0x49,0x40, 0x11,8,0,0,0,0,0,0,0,0x20,0x40};
    loc_receive(fix,sizeof(fix)-1,5);
    assert(!loc.valid);
    loc_receive(fix,sizeof(fix),5);
    assert(loc_query(41,out,6,100)==1);
    assert(loc_query(42,out,7,100)==0);
    loc_receive(fix,sizeof(fix),8);
    assert(!loc.valid);
    assert(loc_request(request,105)==11 && request[3]==LOC_STOP);
    loc_sent(request,105,100);
    reply[1]=3;reply[3]=LOC_STOP;loc_receive(reply,sizeof(reply),106);
    assert(!loc.active && !loc.valid);
    assert(loc_request(request,107)==25 && request[10]==2);
    loc_sent(request,107,100);
    assert(loc_request(request,608)==11 && request[3]==LOC_STOP);
    assert(!loc.owner && !loc.valid);
    return 0;
}
