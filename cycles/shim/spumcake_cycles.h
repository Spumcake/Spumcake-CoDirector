/*
 * The C interface to Cycles that the `cycles` crate calls. A scene is built from triangles in world space,
 * metallic-roughness materials, a camera in glTF's convention (looking down -Z, +Y up), a uniform
 * environment and sun lights, then rendered once into the colour, depth, normal and object-index passes. */

#ifndef SPUMCAKE_CYCLES_H
#define SPUMCAKE_CYCLES_H

#ifdef __cplusplus
extern "C" {
#endif

typedef struct SpcRenderer SpcRenderer;

enum SpcDevice { SPC_DEVICE_CPU = 0, SPC_DEVICE_CUDA = 1, SPC_DEVICE_OPTIX = 2 };

typedef struct SpcSettings {
  int device;          /* SpcDevice */
  int width, height;   /* pixels */
  int samples;
  int denoise;         /* non-zero: OptiX's denoiser on OptiX, OpenImageDenoise otherwise */
  const char *install; /* Cycles' install folder, which holds the compiled GPU kernels */
} SpcSettings;

/* Returns NULL and writes why into `error` when no device of that kind can render. */
SpcRenderer *spc_new(const SpcSettings *settings, char *error, int error_len);
void spc_free(SpcRenderer *renderer);

/* The device that will render, such as "NVIDIA GeForce RTX 5060 Ti (OptiX)". */
void spc_device_name(const SpcRenderer *renderer, char *out, int out_len);

/* Returns the material's index. Colours are linear. */
int spc_add_material(SpcRenderer *renderer,
                     const float base_color[3],
                     float metallic,
                     float roughness,
                     const float emission[3],
                     float emission_strength);

/* `world` is a column-major 4 × 4 matrix. `object_index` is written to the object-index pass. */
void spc_add_mesh(SpcRenderer *renderer,
                  const float *positions,
                  int vertex_count,
                  const unsigned int *indices,
                  int triangle_count,
                  int smooth,
                  int material,
                  const float world[16],
                  int object_index);

/* `world` places a camera that looks down its -Z with +Y up; `yfov` is the vertical field of view. */
void spc_set_camera(SpcRenderer *renderer, const float world[16], float yfov, float near_clip, float far_clip);

void spc_set_environment(SpcRenderer *renderer, const float color[3], float strength);

/* `direction` is where the light travels; `angle` is the sun's angular diameter in radians. */
void spc_add_sun(SpcRenderer *renderer, const float direction[3], const float color[3], float strength, float angle);

/* Renders and fills each buffer that is not NULL, top row first: rgba is width × height × 4 linear floats,
 * depth width × height, normal width × height × 3, object_index width × height. Returns 0 on success. */
int spc_render(SpcRenderer *renderer,
               float *rgba,
               float *depth,
               float *normal,
               float *object_index,
               double *seconds,
               char *error,
               int error_len);

#ifdef __cplusplus
}
#endif

#endif
