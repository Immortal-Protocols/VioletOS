/* Trusted capture inputs. Application game.c is never executed on the host. */
void game_reset(void){}
void game_update(float dt,float x,float y,int down){(void)dt;(void)x;(void)y;(void)down;}
void game_uniforms(float *v){for(int i=0;i<12;i++)v[i]=0;v[0]=v[1]=v[2]=.5f;}
int game_over(void){return 0;}int game_score(void){return 0;}
