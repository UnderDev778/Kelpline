//! Kelpline addition: live blur of whatever is already drawn behind a panel.

use std::slice;

use anyhow::{Context, Result};
use windows::Win32::Graphics::{
    Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
    Direct3D11::*,
    Dxgi::Common::DXGI_SAMPLE_DESC,
};

use crate::directx_renderer::{
    RENDER_TARGET_FORMAT, create_blend_state, create_constant_buffer, create_depth_stencil_state,
    create_fragment_shader, create_opaque_blend_state, create_vertex_shader,
    shader_resources::{ShaderModule, ShaderStage, shader_bytes},
    update_buffer,
};

/// Blurring a smaller copy is cheaper and looks the same once it is soft.
const SHRINK: u32 = 4;

#[derive(Clone, Copy, Debug, Default)]
#[repr(C, align(16))]
struct Params {
    /// The size of one source pixel, as a fraction of the source.
    texel: [f32; 2],
    axis: [f32; 2],
    sigma: f32,
    _pad: [f32; 3],
}

struct Pass {
    vertex: ID3D11VertexShader,
    fragment: ID3D11PixelShader,
}

impl Pass {
    fn new(device: &ID3D11Device, module: ShaderModule) -> Result<Self> {
        Ok(Self {
            vertex: create_vertex_shader(device, shader_bytes(module, ShaderStage::Vertex)?)?,
            fragment: create_fragment_shader(device, shader_bytes(module, ShaderStage::Fragment)?)?,
        })
    }
}

struct Target {
    view: Option<ID3D11RenderTargetView>,
    source: Option<ID3D11ShaderResourceView>,
}

impl Target {
    fn new(device: &ID3D11Device, width: u32, height: u32) -> Result<Self> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: RENDER_TARGET_FORMAT,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let (mut texture, mut view, mut source) = (None, None, None);
        unsafe {
            device.CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture: ID3D11Texture2D = texture.context("no blur texture")?;
            device.CreateRenderTargetView(&texture, None, Some(&mut view))?;
            device.CreateShaderResourceView(&texture, None, Some(&mut source))?;
        }
        Ok(Self { view, source })
    }
}

struct Targets {
    width: u32,
    height: u32,
    front: Target,
    back: Target,
}

pub(crate) struct BackdropBlur {
    down: Pass,
    blur: Pass,
    panel: Pass,
    params: Option<ID3D11Buffer>,
    replace: ID3D11BlendState,
    blend: ID3D11BlendState,
    depth: ID3D11DepthStencilState,
    /// Made on first use, so windows without glass pay nothing.
    targets: Option<Targets>,
}

impl BackdropBlur {
    pub(crate) fn new(device: &ID3D11Device) -> Result<Self> {
        Ok(Self {
            down: Pass::new(device, ShaderModule::BackdropDown)?,
            blur: Pass::new(device, ShaderModule::BackdropBlur)?,
            panel: Pass::new(device, ShaderModule::Backdrop)?,
            params: create_constant_buffer::<Params>(device)?,
            replace: create_opaque_blend_state(device)?,
            blend: create_blend_state(device)?,
            depth: create_depth_stencil_state(device, D3D11_DEPTH_WRITE_MASK_ZERO)?,
            targets: None,
        })
    }

    /// Blurs `frame` into the front target. The caller must bind its own render
    /// target and viewport again afterwards.
    pub(crate) fn capture(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        sampler: &[Option<ID3D11SamplerState>],
        frame: &ID3D11Texture2D,
        size: (u32, u32),
        radius: f32,
    ) -> Result<()> {
        let (width, height) = (
            size.0.div_ceil(SHRINK).max(1),
            size.1.div_ceil(SHRINK).max(1),
        );
        if !matches!(&self.targets, Some(t) if (t.width, t.height) == (width, height)) {
            // Freed first, so a resize never holds two sets at once.
            self.targets = None;
            self.targets = Some(Targets {
                width,
                height,
                front: Target::new(device, width, height)?,
                back: Target::new(device, width, height)?,
            });
        }
        let targets = self.targets.as_ref().context("no blur targets")?;
        let mut source = None;
        unsafe {
            context.OMSetRenderTargets(None, None);
            device.CreateShaderResourceView(frame, None, Some(&mut source))?;
            context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: width as f32,
                Height: height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            context.PSSetSamplers(0, Some(sampler));
        }
        let small = [1.0 / width as f32, 1.0 / height as f32];
        let sigma = (radius / SHRINK as f32 / 2.0).max(0.5);
        let full = [1.0 / size.0 as f32, 1.0 / size.1 as f32];
        let steps = [
            (&self.down, &source, &targets.front, full, [0.0, 0.0]),
            (&self.blur, &targets.front.source, &targets.back, small, [1.0, 0.0]),
            (&self.blur, &targets.back.source, &targets.front, small, [0.0, 1.0]),
        ];
        for (pass, from, to, texel, axis) in steps {
            update_buffer(
                context,
                self.params.as_ref().context("no blur settings")?,
                &[Params {
                    texel,
                    axis,
                    sigma,
                    _pad: [0.0; 3],
                }],
            )?;
            unsafe {
                // A texture can't be read while it is still bound for drawing.
                context.PSSetShaderResources(0, Some(&[None]));
                context.OMSetRenderTargets(Some(slice::from_ref(&to.view)), None);
                context.PSSetConstantBuffers(2, Some(slice::from_ref(&self.params)));
                context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
                context.VSSetShader(&pass.vertex, None);
                context.PSSetShader(&pass.fragment, None);
                context.OMSetBlendState(&self.replace, None, 0xFFFF_FFFF);
                context.PSSetShaderResources(0, Some(slice::from_ref(from)));
                context.Draw(4, 0);
            }
        }
        unsafe { context.PSSetShaderResources(0, Some(&[None])) };
        Ok(())
    }

    /// Draws `count` panels from the shadow buffer, filled with the last capture.
    pub(crate) fn draw_panels(
        &self,
        context: &ID3D11DeviceContext,
        sampler: &[Option<ID3D11SamplerState>],
        shadows: &Option<ID3D11ShaderResourceView>,
        count: u32,
    ) -> Result<()> {
        let targets = self.targets.as_ref().context("nothing was blurred")?;
        unsafe {
            context.VSSetShaderResources(1, Some(slice::from_ref(shadows)));
            context.PSSetShaderResources(1, Some(slice::from_ref(shadows)));
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            context.VSSetShader(&self.panel.vertex, None);
            context.PSSetShader(&self.panel.fragment, None);
            context.OMSetBlendState(&self.blend, None, 0xFFFF_FFFF);
            context.OMSetDepthStencilState(&self.depth, 0);
            context.PSSetSamplers(0, Some(sampler));
            context.PSSetShaderResources(0, Some(slice::from_ref(&targets.front.source)));
            context.DrawInstanced(4, count, 0, 0);
            context.PSSetShaderResources(0, Some(&[None]));
        }
        Ok(())
    }
}
