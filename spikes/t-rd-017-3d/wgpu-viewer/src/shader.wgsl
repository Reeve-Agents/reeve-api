struct Uniforms { mvp: mat4x4<f32>, model: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var samp: sampler;

struct In {
  @location(0) pos: vec3<f32>,
  @location(1) norm: vec3<f32>,
  @location(2) uv: vec2<f32>,
};
struct Out {
  @builtin(position) clip: vec4<f32>,
  @location(0) norm: vec3<f32>,
  @location(1) uv: vec2<f32>,
};

@vertex fn vs(i: In) -> Out {
  var o: Out;
  o.clip = u.mvp * vec4<f32>(i.pos, 1.0);
  o.norm = (u.model * vec4<f32>(i.norm, 0.0)).xyz;
  o.uv = i.uv;
  return o;
}

@fragment fn fs(i: Out) -> @location(0) vec4<f32> {
  let n = normalize(i.norm);
  let l = normalize(vec3<f32>(0.5, 0.8, 0.6));
  let diff = max(dot(n, l), 0.0) * 0.8 + 0.25;
  let c = textureSample(tex, samp, i.uv);
  return vec4<f32>(c.rgb * diff, c.a);
}
