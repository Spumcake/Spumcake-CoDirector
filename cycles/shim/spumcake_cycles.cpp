/*
 * Builds a Cycles scene from what the `cycles` crate hands it and renders it once. Only Cycles' own public
 * scene and session classes are used; Cycles itself is built unchanged. */

#include "spumcake_cycles.h"

#include "device/device.h"
#include "scene/background.h"
#include "scene/camera.h"
#include "scene/integrator.h"
#include "scene/light.h"
#include "scene/mesh.h"
#include "scene/object.h"
#include "scene/pass.h"
#include "scene/scene.h"
#include "scene/shader.h"
#include "scene/shader_graph.h"
#include "scene/shader_nodes.h"
#include "session/buffers.h"
#include "session/output_driver.h"
#include "session/session.h"
#include "util/log.h"
#include "util/path.h"
#include "util/transform.h"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <memory>
#include <mutex>
#include <string>
#include <vector>

using namespace ccl;

namespace {

void put(char *out, const int len, const std::string &text)
{
  if (out && len > 0) {
    std::snprintf(out, len, "%s", text.c_str());
  }
}

/* A column-major 4 × 4 matrix to Cycles' row-major 3 × 4. */
Transform transform_from(const float m[16])
{
  Transform t;
  t.x = make_float4(m[0], m[4], m[8], m[12]);
  t.y = make_float4(m[1], m[5], m[9], m[13]);
  t.z = make_float4(m[2], m[6], m[10], m[14]);
  return t;
}

/* Keeps the finished frame's passes, flipped from Cycles' bottom-up rows to top-down. */
class Capture : public OutputDriver {
 public:
  int width = 0, height = 0;
  float *rgba = nullptr, *depth = nullptr, *normal = nullptr, *object_index = nullptr;
  bool written = false;
  std::string missing;

  void write_render_tile(const Tile &tile) override
  {
    if (!(tile.size == tile.full_size)) {
      return;
    }
    copy(tile, "combined", 4, rgba);
    copy(tile, "depth", 1, depth);
    copy(tile, "normal", 3, normal);
    copy(tile, "object_index", 1, object_index);
    written = true;
  }

 private:
  void copy(const Tile &tile, const char *pass, const int channels, float *out)
  {
    if (out == nullptr) {
      return;
    }
    std::vector<float> pixels(size_t(width) * height * channels);
    if (!tile.get_pass_pixels(pass, channels, pixels.data())) {
      missing += std::string(missing.empty() ? "" : ", ") + pass;
      return;
    }
    const size_t row = size_t(width) * channels;
    for (int y = 0; y < height; y++) {
      std::memcpy(out + y * row, pixels.data() + (height - 1 - y) * row, row * sizeof(float));
    }
  }
};

void add_pass(Scene *scene, const char *name, const PassType type, const PassMode mode = PassMode::NOISY)
{
  Pass *pass = scene->create_node<Pass>();
  pass->set_name(ustring(name));
  pass->set_type(type);
  pass->set_mode(mode);
}

std::once_flag started;

}  // namespace

struct SpcRenderer {
  SessionParams session_params;
  SceneParams scene_params;
  std::unique_ptr<Session> session;
  Scene *scene = nullptr;
  Capture *capture = nullptr;
  std::vector<Shader *> materials;
  /* Lights' own shader: white emission at strength 1, as a Blender light's nodes are. Cycles' default light
   * shader emits nothing, which leaves a light dark whatever its strength. */
  Shader *light_shader = nullptr;
  std::string device_name;
  int width = 0, height = 0;
};

extern "C" {

SpcRenderer *spc_new(const SpcSettings *settings, char *error, const int error_len)
{
  std::call_once(started, [&] {
    log_init(nullptr);
    path_init(settings->install ? settings->install : "");
  });

  const DeviceType type = settings->device == SPC_DEVICE_OPTIX ? DEVICE_OPTIX :
                          settings->device == SPC_DEVICE_CUDA  ? DEVICE_CUDA :
                                                                 DEVICE_CPU;
  DeviceInfo chosen;
  bool found = false, outdated = false;
  for (const DeviceInfo &info : Device::available_devices(DEVICE_MASK(type))) {
    if (info.meets_driver_requirement) {
      chosen = info;
      found = true;
      break;
    }
    outdated = true;
  }
  if (!found) {
    put(error,
        error_len,
        std::string("No ") + Device::string_from_type(type).c_str() +
            (outdated ? " device with a recent enough driver." : " device is available."));
    return nullptr;
  }

  auto *r = new SpcRenderer();
  r->width = settings->width;
  r->height = settings->height;
  r->device_name = chosen.description + " (" + Device::string_from_type(type).c_str() + ")";

  r->session_params.device = chosen;
  r->session_params.background = true;
  r->session_params.samples = settings->samples;
  r->session_params.use_auto_tile = false;
  r->session_params.threads = 0;
  r->scene_params.shadingsystem = SHADINGSYSTEM_SVM;
  r->scene_params.bvh_type = BVH_TYPE_STATIC;

  r->session = std::make_unique<Session>(r->session_params, r->scene_params);
  r->scene = r->session->scene.get();

  auto capture = std::make_unique<Capture>();
  capture->width = r->width;
  capture->height = r->height;
  r->capture = capture.get();
  r->session->set_output_driver(std::move(capture));

  Integrator *integrator = r->scene->integrator;
  integrator->set_aa_samples(settings->samples);
  if (settings->denoise) {
    integrator->set_use_denoise(true);
    integrator->set_denoiser_type(type == DEVICE_OPTIX ? DENOISER_OPTIX : DENOISER_OPENIMAGEDENOISE);
    integrator->set_denoise_use_gpu(type != DEVICE_CPU);
  }

  add_pass(r->scene, "combined", PASS_COMBINED, settings->denoise ? PassMode::DENOISED : PassMode::NOISY);
  add_pass(r->scene, "depth", PASS_DEPTH);
  add_pass(r->scene, "normal", PASS_NORMAL);
  add_pass(r->scene, "object_index", PASS_OBJECT_ID);

  Camera *camera = r->scene->camera;
  camera->set_full_width(r->width);
  camera->set_full_height(r->height);
  return r;
}

void spc_free(SpcRenderer *renderer)
{
  delete renderer;
}

void spc_device_name(const SpcRenderer *renderer, char *out, const int out_len)
{
  put(out, out_len, renderer->device_name);
}

int spc_add_material(SpcRenderer *r,
                     const float base_color[3],
                     const float metallic,
                     const float roughness,
                     const float emission[3],
                     const float emission_strength)
{
  auto graph = std::make_unique<ShaderGraph>();
  PrincipledBsdfNode *bsdf = graph->create_node<PrincipledBsdfNode>();
  bsdf->set_base_color(make_float3(base_color[0], base_color[1], base_color[2]));
  bsdf->set_metallic(metallic);
  bsdf->set_roughness(roughness);
  bsdf->set_emission_color(make_float3(emission[0], emission[1], emission[2]));
  bsdf->set_emission_strength(emission_strength);
  graph->connect(bsdf->output("BSDF"), graph->output()->input("Surface"));

  Shader *shader = r->scene->create_node<Shader>();
  shader->set_graph(std::move(graph));
  shader->tag_update(r->scene);
  r->materials.push_back(shader);
  return int(r->materials.size()) - 1;
}

void spc_add_mesh(SpcRenderer *r,
                  const float *positions,
                  const int vertex_count,
                  const unsigned int *indices,
                  const int triangle_count,
                  const int smooth,
                  const int material,
                  const float world[16],
                  const int object_index)
{
  Mesh *mesh = r->scene->create_node<Mesh>();
  array<Node *> used;
  used.push_back_slow(r->materials.at(material));
  mesh->set_used_shaders(used);

  mesh->resize_mesh(vertex_count, triangle_count);
  packed_float3 *p = mesh->get_position_for_write();
  for (int i = 0; i < vertex_count; i++) {
    p[i] = make_float3(positions[i * 3], positions[i * 3 + 1], positions[i * 3 + 2]);
  }
  int *triangles = mesh->get_triangles().data();
  for (int i = 0; i < triangle_count * 3; i++) {
    triangles[i] = int(indices[i]);
  }
  std::ranges::fill(mesh->get_smooth(), smooth != 0);
  std::ranges::fill(mesh->get_shader(), 0);
  mesh->tag_triangles_modified();
  mesh->tag_shader_modified();
  mesh->tag_smooth_modified();

  Object *object = r->scene->create_node<Object>();
  object->set_geometry(mesh);
  object->set_tfm(transform_from(world));
  object->set_pass_id(object_index);
}

void spc_set_camera(SpcRenderer *r, const float world[16], const float yfov, const float near_clip, const float far_clip)
{
  Camera *camera = r->scene->camera;
  /* glTF cameras look down -Z; Cycles' look down +Z, as Blender's sync flips them. */
  camera->set_matrix(transform_from(world) * transform_scale(1.0f, 1.0f, -1.0f));
  camera->set_camera_type(CAMERA_PERSPECTIVE);
  camera->set_fov(yfov);
  camera->set_nearclip(near_clip);
  camera->set_farclip(far_clip);
  camera->compute_auto_viewplane();
  camera->need_flags_update = true;
  camera->need_device_update = true;
}

void spc_set_environment(SpcRenderer *r, const float color[3], const float strength)
{
  auto graph = std::make_unique<ShaderGraph>();
  BackgroundNode *background = graph->create_node<BackgroundNode>();
  background->set_color(make_float3(color[0], color[1], color[2]));
  background->set_strength(strength);
  graph->connect(background->output("Background"), graph->output()->input("Surface"));
  Shader *shader = r->scene->default_background;
  shader->set_graph(std::move(graph));
  shader->tag_update(r->scene);
}

void spc_add_sun(SpcRenderer *r, const float direction[3], const float color[3], const float strength, const float angle)
{
  SunLight *light = r->scene->create_node<SunLight>();
  light->set_strength(make_float3(color[0], color[1], color[2]) * strength);
  light->set_angle(angle);
  if (r->light_shader == nullptr) {
    auto graph = std::make_unique<ShaderGraph>();
    EmissionNode *emission = graph->create_node<EmissionNode>();
    emission->set_color(make_float3(1.0f, 1.0f, 1.0f));
    emission->set_strength(1.0f);
    graph->connect(emission->output("Emission"), graph->output()->input("Surface"));
    r->light_shader = r->scene->create_node<Shader>();
    r->light_shader->set_graph(std::move(graph));
    r->light_shader->tag_update(r->scene);
  }
  array<Node *> used;
  used.push_back_slow(r->light_shader);
  light->set_used_shaders(used);

  /* A sun shines down its object's -Z. */
  const float3 z = -normalize(make_float3(direction[0], direction[1], direction[2]));
  const float3 helper = fabsf(z.z) < 0.9f ? make_float3(0.0f, 0.0f, 1.0f) : make_float3(1.0f, 0.0f, 0.0f);
  const float3 x = normalize(cross(helper, z));
  const float3 y = cross(z, x);
  Transform tfm;
  tfm.x = make_float4(x.x, y.x, z.x, 0.0f);
  tfm.y = make_float4(x.y, y.y, z.y, 0.0f);
  tfm.z = make_float4(x.z, y.z, z.z, 0.0f);

  Object *object = r->scene->create_node<Object>();
  object->set_geometry(light);
  object->set_tfm(tfm);
  object->set_visibility(PATH_RAY_VISIBILITY_ALL & ~PATH_RAY_VISIBILITY_CAMERA);
}

int spc_render(SpcRenderer *r,
               float *rgba,
               float *depth,
               float *normal,
               float *object_index,
               double *seconds,
               char *error,
               const int error_len)
{
  Capture *capture = r->capture;
  capture->rgba = rgba;
  capture->depth = depth;
  capture->normal = normal;
  capture->object_index = object_index;
  capture->written = false;
  capture->missing.clear();

  BufferParams buffer;
  buffer.width = r->width;
  buffer.height = r->height;
  buffer.full_width = r->width;
  buffer.full_height = r->height;

  const auto start = std::chrono::steady_clock::now();
  r->session->reset(r->session_params, buffer);
  r->session->start();
  r->session->wait();
  if (seconds) {
    *seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  }

  std::string status, substatus;
  r->session->progress.get_status(status, substatus);
  if (r->session->progress.get_error()) {
    put(error, error_len, r->session->progress.get_error_message());
    return 1;
  }
  if (!capture->written) {
    put(error, error_len, "Cycles finished without writing the frame (" + status + ").");
    return 1;
  }
  if (!capture->missing.empty()) {
    put(error, error_len, "Cycles did not write these passes: " + capture->missing + ".");
    return 1;
  }
  return 0;
}

}  // extern "C"
