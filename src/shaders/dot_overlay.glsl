// Dot grid overlay — the dot grid with no background of its own, drawn over a
// wlr-layer-shell wallpaper (the shell's or swaybg's). `type = "dots"`.
// Pixels between the dots are discarded, so the GPU writes and blends only the
// dots themselves.
precision mediump float;

varying vec2 v_coords;
uniform vec2 size;

uniform vec2 u_camera;

const vec4 DOT_COLOR = vec4(1.0, 1.0, 1.0, 1.0);
const float DOT_OPACITY = 0.45;
const float DOT_SPACING = 80.0; // canvas pixels between dots
const float DOT_RADIUS = 1.0; // dot radius in canvas pixels

void main() {
    vec2 canvas_pos = v_coords * size + mod(u_camera, DOT_SPACING);
    vec2 grid = mod(canvas_pos, DOT_SPACING);
    float d = length(min(grid, DOT_SPACING - grid));
    float a = (1.0 - smoothstep(DOT_RADIUS - 0.5, DOT_RADIUS + 0.5, d)) * DOT_OPACITY;
    if (a <= 0.0) {
        discard;
    }
    // premultiplied alpha, like every smithay element
    gl_FragColor = DOT_COLOR * a;
}
