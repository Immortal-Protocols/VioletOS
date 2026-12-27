/*
 * Adapted from Mesa ir3_cmdline.c
 * Copyright © 2014 Rob Clark <robclark@freedesktop.org>
 * SPDX-License-Identifier: MIT
 */
#include "compiler/glsl_types.h"
#include "compiler/spirv/nir_spirv.h"
#include "compiler/spirv/spirv_info.h"
#include "ir3.h"
#include "ir3_compiler.h"
#include "ir3_nir.h"
#include <err.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>
static struct ir3_compiler *compiler;
/* Matches Turnip lower_load_push_constant for a pipeline-local 64-byte range.
 * The output tool does not bind these registers or claim an executable
 * pipeline. */
static bool lower_push(nir_builder *b, nir_instr *instr, void *unused) {
  (void)unused;
  if (instr->type != nir_instr_type_intrinsic)
    return false;
  nir_intrinsic_instr *in = nir_instr_as_intrinsic(instr);
  if (in->intrinsic != nir_intrinsic_load_push_constant)
    return false;
  b->cursor = nir_before_instr(instr);
  nir_def *v = nir_load_const_ir3(b, in->num_components, in->def.bit_size,
                                  nir_ushr_imm(b, in->src[0].ssa, 2),
                                  .base = nir_intrinsic_base(in));
  nir_def_replace(&in->def, v);
  return true;
}

static int read_file(const char *filename, void **ptr, size_t *size) {
  int fd, ret;
  struct stat st;

  *ptr = MAP_FAILED;

  fd = open(filename, O_RDONLY);
  if (fd == -1) {
    warnx("couldn't open `%s'", filename);
    return 1;
  }

  ret = fstat(fd, &st);
  if (ret)
    errx(1, "couldn't stat `%s'", filename);

  if (!S_ISREG(st.st_mode) || st.st_size < 20 || st.st_size > 1048576 ||
      st.st_size % 4) {
    close(fd);
    return 1;
  }
  *size = st.st_size;
  *ptr = mmap(NULL, st.st_size, PROT_READ, MAP_SHARED, fd, 0);
  if (*ptr == MAP_FAILED)
    errx(1, "couldn't map `%s'", filename);

  close(fd);

  return 0;
}

static void debug_func(void *priv, enum nir_spirv_debug_level level,
                       size_t spirv_offset, const char *message) {
  //	printf("%s\n", message);
}

static nir_shader *load_spirv(const char *filename, const char *entry,
                              gl_shader_stage stage) {
  const struct spirv_capabilities spirv_caps = {
      /* Restrict this trusted offline experiment to the demos' shader profile.
       */
      .Shader = true,
  };
  const struct spirv_to_nir_options spirv_options = {.capabilities =
                                                         &spirv_caps,
                                                     .debug = {
                                                         .func = debug_func,
                                                     }};
  nir_shader *nir;
  void *buf;
  size_t size;

  if (read_file(filename, &buf, &size))
    return NULL;
  if (*(const uint32_t *)buf != 0x07230203) {
    munmap(buf, size);
    return NULL;
  }

  nir = spirv_to_nir(buf, size / 4, NULL, 0, /* spec_entries */
                     stage, entry, &spirv_options,
                     ir3_get_compiler_options(compiler));

  munmap(buf, size);
  if (!nir)
    return NULL;
  /* A6xx compiler consumes fragment coordinates as system values. */

  nir_print_shader(nir, stdout);

  return nir;
}

int main(int argc, char **argv) {
  if (argc != 3 && argc != 4)
    return 2;
  if (argc == 4 && strcmp(argv[3], "vertex") && strcmp(argv[3], "fragment"))
    return 2;
  gl_shader_stage stage = (argc == 4 && !strcmp(argv[3], "vertex"))
                              ? MESA_SHADER_VERTEX
                              : MESA_SHADER_FRAGMENT;
  glsl_type_singleton_init_or_ref();
  struct fd_dev_id dev_id = {.gpu_id = 610};
  compiler = ir3_compiler_create(NULL, &dev_id, fd_dev_info_raw(&dev_id),
                                 &(struct ir3_compiler_options){});
  nir_shader *nir = load_spirv(argv[1], "main", stage);
  if (!nir)
    return 3;
  NIR_PASS_V(nir, nir_lower_variable_initializers, nir_var_function_temp);
  NIR_PASS_V(nir, nir_lower_returns);
  NIR_PASS_V(nir, nir_inline_functions);
  NIR_PASS_V(nir, nir_copy_prop);
  NIR_PASS_V(nir, nir_opt_deref);
  nir_remove_non_entrypoints(nir);
  ir3_nir_lower_io_to_temporaries(nir);
  nir_assign_var_locations(nir, nir_var_shader_in, &nir->num_inputs,
                           ir3_glsl_type_size);
  nir_assign_var_locations(nir, nir_var_shader_out, &nir->num_outputs,
                           ir3_glsl_type_size);
  NIR_PASS_V(nir, nir_lower_explicit_io, nir_var_mem_push_const,
             nir_address_format_32bit_offset);
  nir_shader_instructions_pass(nir, lower_push, nir_metadata_none, NULL);
  NIR_PASS_V(nir, nir_lower_io, nir_var_shader_in | nir_var_shader_out,
             ir3_glsl_type_size, (nir_lower_io_options)0);
  nir_lower_int64(nir);
  nir_lower_system_values(nir);
  nir_lower_compute_system_values(nir, NULL);
  nir_shader_gather_info(nir, nir_shader_get_entrypoint(nir));
  const struct ir3_shader_nir_options options = {};
  ir3_finalize_nir(compiler, &options, nir);
  struct ir3_shader *shader = rzalloc_size(NULL, sizeof(*shader));
  shader->compiler = compiler;
  shader->type = stage;
  shader->nir = nir;
  ir3_nir_post_finalize(shader);
  struct ir3_shader_variant *v = rzalloc_size(shader, sizeof(*v));
  v->type = shader->type;
  v->compiler = compiler;
  v->const_state = rzalloc_size(v, sizeof(*v->const_state));
  shader->variants = v;
  shader->variant_count = 1;
  ir3_optimize_loop(compiler, &options, nir);
  /* ir3_context_init clones the NIR and lowers the variant during compilation.
     Calling ir3_nir_lower_variant here as well mutates the original twice. */
  int ret = ir3_compile_shader_nir(compiler, shader, v);
  if (ret)
    return ret;
  uint32_t *binary = ir3_shader_assemble(v);
  if (!binary)
    return 4;
  ir3_shader_disasm(v, binary, stdout);
  FILE *out = fopen(argv[2], "wb");
  if (!out)
    return 5;
  if (fwrite(binary, 4, v->info.sizedwords, out) != v->info.sizedwords)
    return 6;
  if (fclose(out))
    return 7;
  fprintf(stderr, "A610 %s: %u dwords\n", ir3_shader_stage(v),
          v->info.sizedwords);
  return 0;
}
