/* Adapted from wonderdawg's MIT-licensed VioletOS Moon Lander.
   Original attitude controller, thrust ratio, burn rate and landing thresholds.
 */
#include <math.h>
static float sx, sy, vx, vy, angle, omega, fuel, time_s, firing;
static int ended, points, landed;
static float clampf(float a, float lo, float hi) {
  return fmaxf(lo, fminf(hi, a));
}
void game_reset(void) {
  sx = 360;
  sy = 310;
  vx = 0;
  vy = 8;
  angle = omega = 0;
  fuel = 100;
  time_s = firing = 0;
  ended = points = landed = 0;
}
static float ground(float x) {
  if (x > 250 && x < 470)
    return 1280;
  return 1310 + 38 * sinf(x * .018f) + 22 * sinf(x * .041f);
}
void game_update(float dt, float x, float y, int down) {
  (void)y;
  if (ended)
    return;
  dt = clampf(dt, 0, .05f);
  time_s += dt;
  float steer = clampf((x - .5f) * 2, -1, 1);
  float target = down ? steer * .68f : 0;
  float err = target - angle;
  omega = clampf(omega + (err * 16 - omega * 6.4f) * dt, -3.8f, 3.8f);
  angle = clampf(angle + omega * dt, -.78f, .78f);
  const float gravity = 58;
  vy += gravity * dt;
  firing = down && fuel > 0;
  if (firing) {
    vx += sinf(angle) * gravity * 2.48f * dt;
    vy -= cosf(angle) * gravity * 2.48f * dt;
    fuel = fmaxf(0, fuel - 8.6f * dt);
  }
  sx += vx * dt;
  sy += vy * dt;
  if (sx < 20) {
    sx = 20;
    vx = fabsf(vx) * .25f;
  }
  if (sx > 700) {
    sx = 700;
    vx = -fabsf(vx) * .25f;
  }
  if (sy < 170) {
    sy = 170;
    vy = fmaxf(0, vy);
  }
  if (sy + 23 >= ground(sx)) {
    sy = ground(sx) - 23;
    ended = 1;
    landed = sx > 270 && sx < 450 && vy <= 48 && fabsf(vx) <= 28 &&
             fabsf(angle) * 57.29578f <= 20;
    points = landed ? 1000 + (int)(fuel * 10) : 0;
    firing = 0;
  }
}
void game_uniforms(float *o) {
  o[0] = sx / 720;
  o[1] = sy / 1600;
  o[2] = angle;
  o[3] = firing;
  o[4] = fuel / 100;
  o[5] = (float)ended;
  o[6] = (float)landed;
  o[7] = vy;
  o[8] = vx;
  o[9] = time_s;
  o[10] = (float)points;
  o[11] = 0;
}
int game_score(void) { return points; }
int game_over(void) { return ended; }
int game_won(void) { return landed; }
