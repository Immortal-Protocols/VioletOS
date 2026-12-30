#include <math.h>
static float px, bx, by, vx, vy, clock_s, flash;
static unsigned mask;
static int score, dead;
void game_reset(void) {
  px = .5f;
  bx = .5f;
  by = .67f;
  vx = .23f;
  vy = -.38f;
  clock_s = flash = 0;
  mask = 0;
  score = dead = 0;
}
void game_update(float dt, float x, float y, int down) {
  (void)y;
  if (dead)
    return;
  if (dt < 0)
    dt = 0;
  if (dt > .05f)
    dt = .05f;
  if (down) {
    px = fmaxf(.14f, fminf(.86f, x));
  }
  clock_s += dt;
  flash = fmaxf(0, flash - dt * 3);
  // Substeps prevent tunnelling through the thin paddle and targets.
  int steps = (int)ceilf(dt / .005f);
  if (steps < 1)
    steps = 1;
  float h = dt / steps;
  for (int k = 0; k < steps; k++) {
    float previous = by;
    bx += vx * h;
    by += vy * h;
    if (bx < .035f) {
      bx = .035f;
      vx = fabsf(vx);
    }
    if (bx > .965f) {
      bx = .965f;
      vx = -fabsf(vx);
    }
    if (by < .13f) {
      by = .13f;
      vy = fabsf(vy);
    }
    if (vy > 0 && previous < .843f && by >= .843f && fabsf(bx - px) < .15f) {
      by = .842f;
      vy = -fminf(.75f, .40f + score * .012f);
      vx = (bx - px) * 3.1f;
      flash = .6f;
    }
    if (by > 1.02f) {
      dead = 1;
      return;
    }
    for (int i = 0; i < 8; i++) {
      float tx = .17f + (i % 4) * .22f, ty = .25f + (i / 4) * .12f;
      if (!(mask & (1u << i)) && fabsf(bx - tx) < .078f &&
          fabsf(by - ty) < .038f) {
        mask |= 1u << i;
        vy = -vy;
        score++;
        flash = 1;
        break;
      }
    }
    if (mask == 255u) {
      mask = 0;
      by = .56f;
      vy = fabsf(vy);
    }
  }
}
void game_uniforms(float *o) {
  o[0] = px;
  o[1] = bx;
  o[2] = by;
  o[3] = (float)dead;
  o[4] = (float)mask;
  o[5] = (float)score;
  o[6] = flash;
  o[7] = clock_s;
  o[8] = vx;
  o[9] = vy;
  o[10] = o[11] = 0;
}
int game_score(void) { return score; }
int game_over(void) { return dead; }
