// The mascot: pictures of her pieces over triangles a pose has bent (see
// `puppet.rs`). Colours are premultiplied.

cbuffer Place : register(b0)
{
    float4 place;   // ndc = at * xy + zw
    float4 look;    // px per unit, opacity, where the sides fade: left, right
};

cbuffer Kind : register(b1)
{
    float4 tint;    // rgb of a border; w: 1 for a border, 0 for herself
    float4 masked;  // x: 0 nothing, 1 only inside the mask, 2 only outside
};

Texture2D picture : register(t0);
Texture2D hidden : register(t1);
SamplerState linearClamp : register(s0);

struct Corner
{
    float2 at : AT;
    float2 uv : UV;
    float2 mask : MASK;
    float alpha : ALPHA;
    float ground : GROUND;
};

struct Point
{
    float4 at : SV_Position;
    float2 uv : UV;
    float2 mask : MASK;
    float2 much : MUCH;
    float2 sides : SIDES;
};

Point vs(Corner c)
{
    Point p;
    p.at = float4(c.at * place.xy + place.zw, 0.0, 1.0);
    p.uv = c.uv;
    p.mask = c.mask;
    p.much = float2(c.alpha * look.y, c.ground * look.x + 0.5);
    p.sides = look.zw;
    return p;
}

float4 ps(Point p) : SV_Target
{
    float4 c = picture.Sample(linearClamp, p.uv);
    c = tint.w > 0.5 ? float4(tint.rgb, 1.0) * c.a : c;
    float much = p.much.x * saturate(p.much.y);
    // Whoever walks out of her place fades at its sides.
    much *= saturate((p.at.x - p.sides.x) / 16.0) * saturate((p.sides.y - p.at.x) / 16.0);
    float m = hidden.Sample(linearClamp, p.mask).a;
    much *= masked.x > 1.5 ? 1.0 - m : (masked.x > 0.5 ? m : 1.0);
    return c * much;
}
