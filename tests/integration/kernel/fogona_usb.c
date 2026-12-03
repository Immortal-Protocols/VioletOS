// The shipped USB scheduling decision, exercised by the core 0 model.
#include "usb_schedule.h"
unsigned violet_fogona_usb_priority(unsigned timekeeper_ready, unsigned polling_priority) {
  return fg_usb_priority(timekeeper_ready, polling_priority);
}
