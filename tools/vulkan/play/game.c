#include <math.h>
static float ship, clock_s, travel, flash;
static int score, dead;
void game_reset(void) {
  ship = .5f;
  clock_s = 0;
  travel = 0;
  flash = 0;
  score = 0;
  dead = 0;
}
static float center(int n) { return .5f + .26f * sinf((float)n * 2.399963f); }
void game_update(float dt, float x, float y, int down) {
  (void)y;
  if (dead)
    return;
  if (dt < 0)
    dt = 0;
  if (dt > .05f)
    dt = .05f;
  float old = travel;
  if (down) {
    if (x < .08f)
      x = .08f;
    if (x > .92f)
      x = .92f;
    ship += (x - ship) * fminf(1, dt * 18);
  }
  clock_s += dt;
  travel += dt * (.24f + fminf(score * .003f, .12f));
  flash = fmaxf(0, flash - dt * 3);
  // Three simultaneous gates, spaced by one world unit.
  for (int i = -1; i < 3; i++) {
    int n = (int)floorf(old) + i;
    if (n < 0)
      continue;
    float a = old - (float)n, b = travel - (float)n;
    // Screen gate y = .08 + phase * .72. Ship sits at .82.
    float crossing = (.82f - .08f) / .72f;
    if (a < crossing && b >= crossing) {
      if (fabsf(ship - center(n)) > .14f) {
        dead = 1;
        flash = 1;
        return;
      }
      score++;
      flash = .6f;
    }
  }
}
void game_uniforms(float *o) {
  o[0] = ship;
  o[1] = travel;
  o[2] = (float)score;
  o[3] = (float)dead;
  for (int i = 0; i < 3; i++) {
    int n = (int)floorf(travel) + i - 1;
    o[4 + i * 2] = center(n);
    o[5 + i * 2] = n < 0 ? -1.f : .08f + (travel - n) * .72f;
  }
  o[10] = flash;
  o[11] = clock_s;
}
int game_score(void) { return score; }
int game_over(void) { return dead; }
