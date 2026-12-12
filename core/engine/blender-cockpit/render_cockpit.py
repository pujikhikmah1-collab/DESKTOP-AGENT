# ==============================================================================
# FLOWORK OS - SOVEREIGN COCKPIT BLENDER PROCEDURAL GENERATOR v3
# floworkos.com | Author: Awenk Audico & Mr. Flow
# Photorealistic glass & jewel shader pipeline matching reference mockup.
# ==============================================================================

import bpy
import bmesh
import math
import os
import sys

def clear_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)

def setup_render_engine(output_path, width=2560, height=1080):
    scene = bpy.context.scene
    scene.render.engine = 'BLENDER_EEVEE'
    scene.render.resolution_x = width
    scene.render.resolution_y = height
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = 'PNG'
    scene.render.image_settings.color_mode = 'RGBA'
    scene.render.filepath = output_path
    
    eevee = scene.eevee
    eevee.use_bloom = True
    eevee.bloom_intensity = 0.06
    eevee.bloom_radius = 5.0
    eevee.bloom_threshold = 0.9
    eevee.use_ssr = True
    eevee.use_ssr_refraction = True
    eevee.use_gtao = True
    eevee.gtao_distance = 1.0
    
    world = bpy.data.worlds.new("CyberWorld")
    scene.world = world
    world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    if bg:
        bg.inputs['Color'].default_value = (0.002, 0.005, 0.010, 1.0)
        bg.inputs['Strength'].default_value = 0.25

def create_camera():
    cam_data = bpy.data.cameras.new("CockpitCamera")
    cam_data.lens = 32
    cam_data.sensor_width = 36
    cam_obj = bpy.data.objects.new("CockpitCamera", cam_data)
    bpy.context.scene.collection.objects.link(cam_obj)
    bpy.context.scene.camera = cam_obj
    
    # Perfectly frames the ultrawide 2560x1080 view
    cam_obj.location = (0.0, -9.2, 1.65)
    cam_obj.rotation_euler = (math.radians(82.5), 0.0, 0.0)
    return cam_obj

def make_shader(name, base_color=(0.1, 0.1, 0.1, 1.0), roughness=0.3, metallic=0.0, 
                emission_color=(0,0,0,1), emission_strength=0.0, transmission=0.0, ior=1.45, 
                alpha=1.0, coat=0.0):
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    nodes = mat.node_tree.nodes
    nodes.clear()
    
    bsdf = nodes.new(type='ShaderNodeBsdfPrincipled')
    bsdf.inputs['Base Color'].default_value = base_color
    bsdf.inputs['Roughness'].default_value = roughness
    bsdf.inputs['Metallic'].default_value = metallic
    
    if 'Transmission Weight' in bsdf.inputs:
        bsdf.inputs['Transmission Weight'].default_value = transmission
    elif 'Transmission' in bsdf.inputs:
        bsdf.inputs['Transmission'].default_value = transmission
        
    bsdf.inputs['IOR'].default_value = ior
    
    if 'Coat Weight' in bsdf.inputs:
        bsdf.inputs['Coat Weight'].default_value = coat
        if 'Coat Roughness' in bsdf.inputs:
            bsdf.inputs['Coat Roughness'].default_value = 0.02
    elif 'Clearcoat' in bsdf.inputs:
        bsdf.inputs['Clearcoat'].default_value = coat
        
    if 'Emission Color' in bsdf.inputs:
        bsdf.inputs['Emission Color'].default_value = emission_color
        bsdf.inputs['Emission Strength'].default_value = emission_strength
    elif 'Emission' in bsdf.inputs:
        bsdf.inputs['Emission'].default_value = emission_color
        if 'Emission Strength' in bsdf.inputs:
            bsdf.inputs['Emission Strength'].default_value = emission_strength
            
    if 'Alpha' in bsdf.inputs:
        bsdf.inputs['Alpha'].default_value = alpha
        
    out = nodes.new(type='ShaderNodeOutputMaterial')
    mat.node_tree.links.new(bsdf.outputs['BSDF'], out.inputs['Surface'])
    
    if transmission > 0.0 or alpha < 1.0:
        mat.blend_method = 'BLEND'
        mat.shadow_method = 'HASHED'
        mat.use_screen_refraction = True
        
    return mat

def create_lighting():
    # Subtle rim lights to catch glass bevels
    l_top = bpy.data.lights.new(name="VisorRimLight", type='AREA')
    l_top.energy = 80
    l_top.color = (0.2, 0.85, 1.0)
    l_top.size = 8.0
    o_top = bpy.data.objects.new(name="VisorRimLight", object_data=l_top)
    o_top.location = (0.0, 0.0, 4.5)
    o_top.rotation_euler = (math.radians(60), 0, 0)
    bpy.context.scene.collection.objects.link(o_top)
    
    # Desk Specular Light (crisp reflection on buttons)
    l_desk = bpy.data.lights.new(name="DeskSpecLight", type='AREA')
    l_desk.energy = 90
    l_desk.color = (0.8, 0.95, 1.0)
    l_desk.size = 3.5
    o_desk = bpy.data.objects.new(name="DeskSpecLight", object_data=l_desk)
    o_desk.location = (0.0, -6.5, 3.2)
    o_desk.rotation_euler = (math.radians(45), 0, 0)
    bpy.context.scene.collection.objects.link(o_desk)

def build_grid_floor():
    # Perspective Cyber Grid on the floor plane
    bpy.ops.mesh.primitive_plane_add(size=24, location=(0, 0.5, -0.6))
    grid = bpy.context.active_object
    grid.name = "CyberGrid"
    
    mat = bpy.data.materials.new(name="GridWireMat")
    mat.use_nodes = True
    nodes = mat.node_tree.nodes
    nodes.clear()
    
    wire = nodes.new(type='ShaderNodeWireframe')
    wire.inputs['Size'].default_value = 0.018
    
    em = nodes.new(type='ShaderNodeEmission')
    em.inputs['Color'].default_value = (0.0, 0.55, 0.75, 1.0)
    em.inputs['Strength'].default_value = 0.8
    
    tr = nodes.new(type='ShaderNodeBsdfTransparent')
    mix = nodes.new(type='ShaderNodeMixShader')
    out = nodes.new(type='ShaderNodeOutputMaterial')
    
    mat.node_tree.links.new(wire.outputs['Fac'], mix.inputs['Fac'])
    mat.node_tree.links.new(tr.outputs['BSDF'], mix.inputs[1])
    mat.node_tree.links.new(em.outputs['Emission'], mix.inputs[2])
    mat.node_tree.links.new(mix.outputs['Shader'], out.inputs['Surface'])
    
    mat.blend_method = 'BLEND'
    grid.data.materials.append(mat)

def build_top_hologram_visor():
    # 1. Main Glass Visor Panel (dark transparent obsidian glass)
    bpy.ops.mesh.primitive_plane_add(size=1.0, location=(0.0, 1.2, 2.35))
    visor = bpy.context.active_object
    visor.name = "VisorGlassBody"
    visor.scale = (7.8, 1.95, 1.0)
    visor.rotation_euler = (math.radians(88.0), 0, 0)
    
    visor_glass = make_shader(
        "VisorGlassShader",
        base_color=(0.004, 0.012, 0.022, 0.88),
        roughness=0.04,
        transmission=0.82,
        coat=1.0,
        emission_color=(0.0, 0.8, 1.0, 1.0),
        emission_strength=0.08
    )
    visor.data.materials.append(visor_glass)
    
    # Visor Border Glowing Neon Rails (Curved Rim)
    for y_off, z_off in [(0.01, 1.0), (0.01, -1.0)]:
        bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 1.19 + y_off, 2.35 + z_off))
        rail = bpy.context.active_object
        rail.scale = (7.85, 0.015, 0.025)
        rail.rotation_euler = (math.radians(88.0), 0, 0)
        rail_mat = make_shader("VisorRailShader", emission_color=(0.0, 0.92, 1.0, 1.0), emission_strength=4.0)
        rail.data.materials.append(rail_mat)
        
    # Vertical side rails
    for x_off in [-3.92, 3.92]:
        bpy.ops.mesh.primitive_cube_add(size=1.0, location=(x_off, 1.20, 2.35))
        s_rail = bpy.context.active_object
        s_rail.scale = (0.025, 0.015, 2.0)
        s_rail.rotation_euler = (math.radians(88.0), 0, 0)
        s_rail_mat = make_shader("VisorSideRailShader", emission_color=(0.0, 0.92, 1.0, 1.0), emission_strength=3.5)
        s_rail.data.materials.append(s_rail_mat)

    # 2. Left Side: Cyber Code Editor Container
    bpy.ops.mesh.primitive_plane_add(size=1.0, location=(-2.2, 1.18, 2.35))
    code_box = bpy.context.active_object
    code_box.name = "CodeContainer"
    code_box.scale = (2.8, 1.45, 1.0)
    code_box.rotation_euler = (math.radians(88.0), 0, 0)
    
    code_box_mat = make_shader(
        "CodeContainerMat",
        base_color=(0.003, 0.008, 0.015, 0.95),
        roughness=0.1,
        metallic=0.7,
        emission_color=(0.0, 0.85, 1.0, 1.0),
        emission_strength=0.15
    )
    code_box.data.materials.append(code_box_mat)
    
    # Header bar "RE FLOW | LATEST FILE - models.json"
    bpy.ops.mesh.primitive_plane_add(size=1.0, location=(-2.2, 1.17, 2.95))
    hdr = bpy.context.active_object
    hdr.scale = (2.7, 0.12, 1.0)
    hdr.rotation_euler = (math.radians(88.0), 0, 0)
    hdr_mat = make_shader("HdrMat", base_color=(0.01, 0.04, 0.08, 1.0), emission_color=(0.0, 0.88, 1.0, 1.0), emission_strength=1.8)
    hdr.data.materials.append(hdr_mat)

    # Code Lines
    code_lines = [
        (0.40, 1.8, -0.3, (0.0, 0.90, 1.0, 1.0)),
        (0.25, 2.2, -0.1, (0.3, 0.95, 0.6, 1.0)),
        (0.10, 1.4, -0.5, (1.0, 0.80, 0.2, 1.0)),
        (-0.05, 2.0, -0.2, (0.8, 0.40, 1.0, 1.0)),
        (-0.20, 1.6, -0.4, (0.2, 0.85, 1.0, 1.0)),
        (-0.35, 2.1, -0.15, (0.4, 0.90, 0.7, 1.0)),
        (-0.50, 1.2, -0.6, (0.7, 0.50, 0.9, 1.0)),
    ]
    for y_rel, x_len, x_off, col in code_lines:
        bpy.ops.mesh.primitive_plane_add(size=1.0, location=(-2.2 + x_off, 1.17, 2.35 + y_rel))
        l_obj = bpy.context.active_object
        l_obj.scale = (x_len * 0.9, 0.038, 1.0)
        l_obj.rotation_euler = (math.radians(88.0), 0, 0)
        l_mat = make_shader(f"CodeLine_{y_rel}", emission_color=col, emission_strength=2.2)
        l_obj.data.materials.append(l_mat)

    # 3. Center/Right: Crystal Glass Plasma Sphere
    cx, cy, cz = 1.65, 1.15, 2.35
    bpy.ops.mesh.primitive_uv_sphere_add(segments=48, ring_count=24, radius=0.88, location=(cx, cy, cz))
    bubble = bpy.context.active_object
    bubble.name = "PlasmaBubble"
    
    # Pure refractive glass bubble
    bubble_mat = make_shader(
        "PlasmaBubbleShader",
        base_color=(0.01, 0.08, 0.18, 0.25),
        roughness=0.02,
        transmission=0.98,
        ior=1.45,
        coat=1.0,
        emission_color=(0.0, 0.85, 1.0, 1.0),
        emission_strength=0.15
    )
    bubble.data.materials.append(bubble_mat)

    # Glowing Cyan Wireframe Isometric Cube
    bpy.ops.mesh.primitive_cube_add(size=0.60, location=(cx, cy, cz))
    cube = bpy.context.active_object
    cube.name = "WireframeCube"
    cube.rotation_euler = (math.radians(35.26), math.radians(45.0), math.radians(15.0))
    
    cube_mat = bpy.data.materials.new(name="WireframeCubeMat")
    cube_mat.use_nodes = True
    nodes = cube_mat.node_tree.nodes
    nodes.clear()
    
    wire = nodes.new(type='ShaderNodeWireframe')
    wire.inputs['Size'].default_value = 0.04
    em = nodes.new(type='ShaderNodeEmission')
    em.inputs['Color'].default_value = (0.0, 0.95, 1.0, 1.0)
    em.inputs['Strength'].default_value = 4.5
    tr = nodes.new(type='ShaderNodeBsdfTransparent')
    mix = nodes.new(type='ShaderNodeMixShader')
    out = nodes.new(type='ShaderNodeOutputMaterial')
    
    cube_mat.node_tree.links.new(wire.outputs['Fac'], mix.inputs['Fac'])
    cube_mat.node_tree.links.new(tr.outputs['BSDF'], mix.inputs[1])
    cube_mat.node_tree.links.new(em.outputs['Emission'], mix.inputs[2])
    cube_mat.node_tree.links.new(mix.outputs['Shader'], out.inputs['Surface'])
    cube_mat.blend_method = 'BLEND'
    cube.data.materials.append(cube_mat)

    # 4 Orbiting Colorful Spheres
    orbs = [
        ("OrbGold", (cx + 0.62, cy - 0.15, cz + 0.28), (1.0, 0.75, 0.1, 1.0), 3.5),
        ("OrbCyan", (cx - 0.65, cy + 0.15, cz - 0.22), (0.0, 0.95, 1.0, 1.0), 3.8),
        ("OrbRuby", (cx + 0.22, cy + 0.20, cz + 0.52), (1.0, 0.18, 0.40, 1.0), 3.5),
        ("OrbEmerald", (cx - 0.32, cy - 0.25, cz - 0.42), (0.1, 0.95, 0.45, 1.0), 3.5),
    ]
    for o_name, loc, col, strength in orbs:
        bpy.ops.mesh.primitive_uv_sphere_add(segments=20, ring_count=10, radius=0.08, location=loc)
        sph = bpy.context.active_object
        sph.name = o_name
        s_mat = make_shader(f"Mat_{o_name}", base_color=col, emission_color=col, emission_strength=strength, roughness=0.05)
        sph.data.materials.append(s_mat)

    # Floating Holographic Data Card & Radar Disc beside bubble
    bpy.ops.mesh.primitive_plane_add(size=1.0, location=(2.95, 1.17, 2.45))
    card = bpy.context.active_object
    card.scale = (0.75, 0.55, 1.0)
    card.rotation_euler = (math.radians(88.0), 0, math.radians(-6.0))
    card_mat = make_shader("HoloCardShader", base_color=(0.01, 0.05, 0.10, 0.85), transmission=0.7, 
                           emission_color=(0.0, 0.88, 1.0, 1.0), emission_strength=0.8)
    card.data.materials.append(card_mat)

def build_cockpit_desk_and_buttons():
    # 1. Sweeping Curved Lightpipe Rim along front edge of cockpit
    curve_data = bpy.data.curves.new(name="CockpitRimCurve", type='CURVE')
    curve_data.dimensions = '3D'
    spline = curve_data.splines.new(type='BEZIER')
    spline.bezier_points.add(4)
    
    pts = [
        (-5.5, -2.8, 0.20),
        (-2.6, -3.8, 0.45),
        (0.0, -4.1, 0.50),
        (2.6, -3.8, 0.45),
        (5.5, -2.8, 0.20)
    ]
    for i, pt in enumerate(pts):
        bp = spline.bezier_points[i]
        bp.co = pt
        bp.handle_left_type = 'AUTO'
        bp.handle_right_type = 'AUTO'
        
    rim_obj = bpy.data.objects.new("CockpitLightPipe", curve_data)
    bpy.context.scene.collection.objects.link(rim_obj)
    curve_data.bevel_depth = 0.04
    curve_data.bevel_resolution = 4
    
    cyan_pipe = make_shader(
        "CyanPipeShader",
        base_color=(0.0, 0.90, 1.0, 1.0),
        roughness=0.05,
        emission_color=(0.0, 0.95, 1.0, 1.0),
        emission_strength=4.5
    )
    rim_obj.data.materials.append(cyan_pipe)

    # 2. Obsidian Console Desk Surface
    mesh = bpy.data.meshes.new("ConsoleDeskMesh")
    desk_obj = bpy.data.objects.new("ConsoleDeskSurface", mesh)
    bpy.context.scene.collection.objects.link(desk_obj)
    
    bm = bmesh.new()
    num_seg = 32
    v_front, v_back = [], []
    for i in range(num_seg + 1):
        t = i / num_seg
        angle = (t - 0.5) * 1.55
        x = math.sin(angle) * 5.4
        y_f = -4.1 - math.cos(angle) * 0.45
        y_b = -2.8 - math.cos(angle) * 0.35
        z_f = 0.48 - (x/5.6)**2 * 0.28
        z_b = 0.25 - (x/5.6)**2 * 0.28
        v_front.append(bm.verts.new((x, y_f, z_f)))
        v_back.append(bm.verts.new((x, y_b, z_b)))
        
    bm.verts.ensure_lookup_table()
    for i in range(num_seg):
        bm.faces.new([v_front[i], v_front[i+1], v_back[i+1], v_back[i]])
    bm.to_mesh(mesh)
    bm.free()
    
    obsidian_mat = make_shader(
        "ObsidianDeskShader",
        base_color=(0.010, 0.016, 0.024, 1.0),
        roughness=0.12,
        metallic=0.92,
        coat=1.0
    )
    desk_obj.data.materials.append(obsidian_mat)

    # 3. Center Pod Housing
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, -4.05, 0.52))
    pod = bpy.context.active_object
    pod.name = "CenterPodHousing"
    pod.scale = (3.4, 0.72, 0.12)
    pod.rotation_euler = (math.radians(16.0), 0, 0)
    
    bev = pod.modifiers.new(name="Bevel", type='BEVEL')
    bev.width = 0.08
    bev.segments = 3
    
    pod_mat = make_shader("PodHousingShader", base_color=(0.006, 0.010, 0.016, 1.0), roughness=0.18, metallic=0.85)
    pod.data.materials.append(pod_mat)

    # 4. The 4 Photorealistic Crystal Jewel Buttons:
    # Rich, deep, saturated jewel body + crisp curved specular glass highlight:
    # 1. Tarot Oracle: Deep Amethyst Violet (#4a154b / #581c87)
    # 2. Shutdown Timer: Deep Sapphire Navy (#0f172a / #1e3a8a)
    # 3. MrFlow CLI: Deep Emerald Jade (#064e3b / #0f766e)
    # 4. 9Router: Deep Topaz Bronze Amber (#78350f / #92400e)
    buttons = [
        ("TarotOracle", -1.20, (0.28, 0.05, 0.42, 1.0), (0.75, 0.25, 0.95, 1.0), "TAROT ORACLE"),
        ("ShutdownTimer", -0.40, (0.04, 0.16, 0.38, 1.0), (0.15, 0.65, 0.95, 1.0), "SHUTDOWN TIMER"),
        ("MrFlowCLI", 0.40, (0.04, 0.32, 0.28, 1.0), (0.10, 0.92, 0.70, 1.0), "MRFLOW CLI"),
        ("NineRouter", 1.20, (0.42, 0.20, 0.05, 1.0), (0.95, 0.55, 0.12, 1.0), "9ROUTER")
    ]
    
    for name, x, dark_body, rim_glow, label in buttons:
        # Base Jewel Solid Body
        bpy.ops.mesh.primitive_cube_add(size=1.0, location=(x, -4.02, 0.56))
        btn = bpy.context.active_object
        btn.name = f"JewelBtn_{name}"
        btn.scale = (0.70, 0.48, 0.08)
        btn.rotation_euler = (math.radians(16.0), 0, 0)
        
        b = btn.modifiers.new(name="Bevel", type='BEVEL')
        b.width = 0.16
        b.segments = 4
        
        j_mat = make_shader(
            f"JewelMat_{name}",
            base_color=dark_body,
            roughness=0.08,
            metallic=0.15,
            transmission=0.35,
            ior=1.52,
            coat=1.0,
            emission_color=rim_glow,
            emission_strength=0.45
        )
        btn.data.materials.append(j_mat)

        # Specular Curved Glass Sheen (upper half arc)
        bpy.ops.mesh.primitive_plane_add(size=1.0, location=(x, -3.98, 0.615))
        sheen = bpy.context.active_object
        sheen.name = f"Sheen_{name}"
        sheen.scale = (0.64, 0.18, 1.0)
        sheen.rotation_euler = (math.radians(16.0), 0, 0)
        
        sheen_mat = make_shader(
            f"SheenShader_{name}",
            base_color=(1.0, 1.0, 1.0, 1.0),
            roughness=0.01,
            transmission=0.92,
            emission_color=(1.0, 1.0, 1.0, 1.0),
            emission_strength=1.6,
            alpha=0.60
        )
        sheen.data.materials.append(sheen_mat)

        # Inner Glowing Icon / Label Plate
        bpy.ops.mesh.primitive_plane_add(size=1.0, location=(x, -4.04, 0.61))
        icon_plate = bpy.context.active_object
        icon_plate.name = f"IconPlate_{name}"
        icon_plate.scale = (0.55, 0.15, 1.0)
        icon_plate.rotation_euler = (math.radians(16.0), 0, 0)
        
        ic_mat = make_shader(
            f"IconMat_{name}",
            base_color=(1.0, 1.0, 1.0, 1.0),
            emission_color=(1.0, 1.0, 1.0, 1.0),
            emission_strength=2.2,
            roughness=0.1
        )
        icon_plate.data.materials.append(ic_mat)

def build_side_telemetry_wings():
    # Left Wing Screen: Financial / Crypto tickers
    bpy.ops.mesh.primitive_plane_add(size=1.0, location=(-3.0, -3.6, 0.54))
    scr_l = bpy.context.active_object
    scr_l.name = "LeftTelemetryWing"
    scr_l.scale = (1.45, 0.68, 1.0)
    scr_l.rotation_euler = (math.radians(18.0), math.radians(-14.0), math.radians(12.0))
    scr_mat = make_shader("ScrWingMat", base_color=(0.008, 0.02, 0.04, 0.92), roughness=0.1, metallic=0.9,
                          emission_color=(0.0, 0.85, 1.0, 1.0), emission_strength=0.35)
    scr_l.data.materials.append(scr_mat)

    # Right Wing Screen: System Performance
    bpy.ops.mesh.primitive_plane_add(size=1.0, location=(3.0, -3.6, 0.54))
    scr_r = bpy.context.active_object
    scr_r.name = "RightTelemetryWing"
    scr_r.scale = (1.45, 0.68, 1.0)
    scr_r.rotation_euler = (math.radians(18.0), math.radians(14.0), math.radians(-12.0))
    scr_r.data.materials.append(scr_mat)

def build_bottom_dock_tray():
    # Floating Double-Deck Icon Tray directly underneath the console
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, -4.55, 0.30))
    tray = bpy.context.active_object
    tray.name = "DockTrayBase"
    tray.scale = (4.6, 0.82, 0.04)
    tray.rotation_euler = (math.radians(24.0), 0, 0)
    
    bev = tray.modifiers.new(name="Bevel", type='BEVEL')
    bev.width = 0.06
    bev.segments = 3
    
    t_mat = make_shader("DockTrayShader", base_color=(0.006, 0.012, 0.020, 0.9), roughness=0.12, metallic=0.85, coat=0.8)
    tray.data.materials.append(t_mat)
    
    # Row 1: 8 Cyan Glowing Squircle Icons
    for i in range(8):
        x = -1.86 + i * 0.53
        bpy.ops.mesh.primitive_cube_add(size=1.0, location=(x, -4.45, 0.34))
        ic = bpy.context.active_object
        ic.name = f"DockR1_{i}"
        ic.scale = (0.21, 0.21, 0.03)
        ic.rotation_euler = (math.radians(24.0), 0, 0)
        
        b = ic.modifiers.new(name="Bevel", type='BEVEL')
        b.width = 0.24
        b.segments = 3
        
        ic_mat = make_shader(
            f"DockR1Shader_{i}",
            base_color=(0.01, 0.05, 0.10, 1.0),
            roughness=0.08,
            emission_color=(0.0, 0.88, 1.0, 1.0),
            emission_strength=1.8,
            coat=1.0
        )
        ic.data.materials.append(ic_mat)
        
    # Row 2: 8 Vibrant Multi-Color Launcher Icons
    colors_row2 = [
        (1.0, 0.72, 0.10, 1.0),   # Gold Web
        (0.0, 0.92, 1.00, 1.0),   # Cyan Eye
        (0.2, 0.55, 1.00, 1.0),   # Blue CLI
        (0.7, 0.25, 0.95, 1.0),   # Purple Vault
        (1.0, 0.22, 0.32, 1.0),   # Red Media
        (1.0, 0.52, 0.12, 1.0),   # Orange 3D
        (0.1, 0.95, 0.42, 1.0),   # Green Shield
        (1.0, 0.82, 0.18, 1.0),   # Golden Spark
    ]
    for i, col in enumerate(colors_row2):
        x = -1.86 + i * 0.53
        bpy.ops.mesh.primitive_cube_add(size=1.0, location=(x, -4.66, 0.26))
        ic2 = bpy.context.active_object
        ic2.name = f"DockR2_{i}"
        ic2.scale = (0.21, 0.21, 0.03)
        ic2.rotation_euler = (math.radians(24.0), 0, 0)
        
        b2 = ic2.modifiers.new(name="Bevel", type='BEVEL')
        b2.width = 0.24
        b2.segments = 3
        
        ic2_mat = make_shader(
            f"DockR2Shader_{i}",
            base_color=(col[0]*0.15, col[1]*0.15, col[2]*0.15, 1.0),
            roughness=0.06,
            emission_color=col,
            emission_strength=2.2,
            coat=1.0
        )
        ic2.data.materials.append(ic2_mat)

def setup_compositor():
    scene = bpy.context.scene
    scene.use_nodes = True
    tree = scene.node_tree
    tree.nodes.clear()
    
    rl = tree.nodes.new(type='CompositorNodeRLayers')
    glare = tree.nodes.new(type='CompositorNodeGlare')
    glare.glare_type = 'FOG_GLOW'
    glare.quality = 'HIGH'
    glare.threshold = 0.82
    glare.size = 7
    
    comp = tree.nodes.new(type='CompositorNodeComposite')
    tree.links.new(rl.outputs['Image'], glare.inputs['Image'])
    tree.links.new(glare.outputs['Image'], comp.inputs['Image'])

def main():
    output_path = "/opt/floworkos/theme/wallpaper/cockpit_blender_2d.png"
    os.makedirs(os.path.dirname(output_path), exist_ok=True)
    
    print(f"[*] Initializing Blender Scene v3 for {output_path}...")
    clear_scene()
    setup_render_engine(output_path, 2560, 1080)
    create_camera()
    create_lighting()
    
    print("[*] Generating 3D Cockpit Geometry and Photorealistic Shaders...")
    build_grid_floor()
    build_top_hologram_visor()
    build_cockpit_desk_and_buttons()
    build_side_telemetry_wings()
    build_bottom_dock_tray()
    setup_compositor()
    
    print("[*] Rendering 2560x1080 Eevee Frame...")
    bpy.ops.render.render(write_still=True)
    print(f"[✓] Render completed successfully! Saved to {output_path}")

if __name__ == "__main__":
    main()
