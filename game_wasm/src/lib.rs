mod linalg;

use linalg::{trainer_can_see, Vec2};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use std::f32::consts::PI;

const WIDTH: usize = 240;
const HEIGHT: usize = 160;
const BTN_UP: u8 = 1 << 0;
const BTN_DOWN: u8 = 1 << 1;
const BTN_LEFT: u8 = 1 << 2;
const BTN_RIGHT: u8 = 1 << 3;

// Opsi 1: vektor dorong arus sungai w = (wx, wy), dalam piksel per frame
const WIND_X: f32 = 0.7;
const WIND_Y: f32 = 0.0;

// Opsi 2: kecepatan jalan Trainer saat patroli, dalam piksel per frame
const TRAINER_SPEED: f32 = 0.5;

// Opsi 3: Trainer kedua (diam) punya jarak dan sudut pandang berbeda
const T1_RANGE: f32 = 72.0; // harus sama dengan angka di trainer_can_see Trainer pertama
const T1_FOV: f32 = 60.0;
const T2_RANGE: f32 = 80.0;
const T2_FOV: f32 = 100.0;

// Opsi 4: skala panah vektor kecepatan pemain dan sprite
const VEL_ARROW_SCALE: f32 = 6.0;
const PLAYER_SPRITE: &[u8] = include_bytes!("player.rgba");
const TRAINER_SPRITE: &[u8] = include_bytes!("trainer.rgba");
const TRAINER2_SPRITE: &[u8] = include_bytes!("trainer2.rgba");


// 0 = Rumput, 1 = Dinding, 2 = Lantai Es, 3 = Arus Sungai
const MAP: [[u8; 15]; 10] = [
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    [1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 2, 2, 2, 0, 1, 0, 2, 2, 2, 2, 0, 0, 1],
    [1, 0, 2, 2, 2, 0, 0, 0, 2, 2, 2, 2, 0, 1, 1],
    [1, 0, 2, 2, 2, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 1, 1, 0, 0, 1],
    [1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 0, 0, 0, 0, 3, 3, 3, 3, 0, 1, 1, 0, 1],
    [1, 0, 0, 0, 0, 0, 3, 3, 3, 3, 0, 0, 0, 0, 1],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
];

#[allow(dead_code)]
#[derive(Serialize, Deserialize)]
pub struct SaveState {
    pub pos_x: f32,
    pub pos_y: f32,
    pub map_id: String,
}

#[wasm_bindgen]
pub struct GameEngine {
    buffer: Vec<u8>,
    player_pos: Vec2,
    player_vel: Vec2,
    trainer_pos: Vec2,
    trainer_dir: Vec2,
    spotted: bool,
    input_mask: u8,
    patrol_p1: Vec2,
    patrol_p2: Vec2,
    patrol_to_p2: bool,
    // Opsi 3: Trainer kedua
    trainer2_pos: Vec2,
    trainer2_dir: Vec2,
}

#[wasm_bindgen]
impl GameEngine {
    #[wasm_bindgen(constructor)]
    pub fn new(pos_x: f32, pos_y: f32) -> Self {
        console_error_panic_hook::set_once();
        let mut engine = Self {
            buffer: vec![0; WIDTH * HEIGHT * 4],
            player_pos: Vec2::new(pos_x, pos_y),
            player_vel: Vec2::new(0.0, 0.0),
            trainer_pos: Vec2::new(176.0, 96.0),
            trainer_dir: Vec2::new(-1.0, 0.0),
            spotted: false,
            input_mask: 0,
            patrol_p1: Vec2::new(128.0, 96.0),
            patrol_p2: Vec2::new(208.0, 96.0),
            patrol_to_p2: false,
            trainer2_pos: Vec2::new(192.0, 32.0),
            trainer2_dir: Vec2::new(-1.0, 0.0),
        };
        engine.render();
        engine
    }

    pub fn set_input(&mut self, mask: u8) {
        self.input_mask = mask;
    }

    pub fn get_buffer_ptr(&self) -> *const u8 {
        self.buffer.as_ptr()
    }

    pub fn is_spotted(&self) -> bool {
        self.spotted
    }

    pub fn get_pos_x(&self) -> f32 {
        self.player_pos.x
    }

    pub fn get_pos_y(&self) -> f32 {
        self.player_pos.y
    }

    pub fn update(&mut self) {
        let mut input = Vec2::new(0.0, 0.0);
        if self.input_mask & BTN_UP != 0 {
            input.y -= 1.0;
        }
        if self.input_mask & BTN_DOWN != 0 {
            input.y += 1.0;
        }
        if self.input_mask & BTN_LEFT != 0 {
            input.x -= 1.0;
        }
        if self.input_mask & BTN_RIGHT != 0 {
            input.x += 1.0;
        }

        let tile = self.tile_at(self.player_pos.x + 8.0, self.player_pos.y + 8.0);
        if tile == 2 {
            if input.norm() > 0.0 {
                let target = input.normalize().scale(1.6);
                self.player_vel = self.player_vel.add(target.sub(self.player_vel).scale(0.1));
            }
        } else {
            self.player_vel = input.normalize().scale(1.5);
        }
        
        // Opsi 1: Wind Zone / Arus Sungai, v_baru = v + w
        if tile == 3 {
            let w = Vec2::new(WIND_X, WIND_Y);
            self.player_vel = self.player_vel.add(w);
        }

        let mut next = self.player_pos.add(self.player_vel);
        if self.hits_wall(next.x, self.player_pos.y) {
            self.player_vel = self.player_vel.slide_along_wall(Vec2::new(1.0, 0.0));
            next.x = self.player_pos.x;
        }
        if self.hits_wall(next.x, next.y) {
            self.player_vel = self.player_vel.slide_along_wall(Vec2::new(0.0, 1.0));
            next.y = self.player_pos.y;
        }
        self.player_pos = next;
        
        // Opsi 2: NPC Trainer Patroli, arah = normalize(tujuan - posisi)
        let tujuan = if self.patrol_to_p2 { self.patrol_p2 } else { self.patrol_p1 };
        let ke_tujuan = tujuan.sub(self.trainer_pos);
        if ke_tujuan.norm() <= TRAINER_SPEED {
            self.trainer_pos = tujuan;
            self.patrol_to_p2 = !self.patrol_to_p2;
        } else {
            self.trainer_dir = ke_tujuan.normalize();
            self.trainer_pos = self.trainer_pos.add(self.trainer_dir.scale(TRAINER_SPEED));
        }

        self.spotted = trainer_can_see(
            self.trainer_pos,
            self.trainer_dir,
            self.player_pos,
            72.0,
            60.0,
        );
        // Opsi 3: Trainer kedua (diam), jarak 80 dan sudut pandang 100 derajat
        let spotted2 = trainer_can_see(
            self.trainer2_pos,
            self.trainer2_dir,
            self.player_pos,
            T2_RANGE,
            T2_FOV,
        );
        self.spotted = self.spotted || spotted2;
        self.render();
    }

    fn tile_at(&self, px: f32, py: f32) -> u8 {
        let tx = (px.floor() as i32).div_euclid(16).clamp(0, 14) as usize;
        let ty = (py.floor() as i32).div_euclid(16).clamp(0, 9) as usize;
        MAP[ty][tx]
    }

    fn is_solid(&self, px: f32, py: f32) -> bool {
        self.tile_at(px, py) == 1
    }

    fn hits_wall(&self, x: f32, y: f32) -> bool {
        let min_x = x + 2.0;
        let max_x = x + 13.9;
        let min_y = y + 2.0;
        let max_y = y + 13.9;
        self.is_solid(min_x, min_y)
            || self.is_solid(max_x, min_y)
            || self.is_solid(min_x, max_y)
            || self.is_solid(max_x, max_y)
    }

    /// Gambar sprite 16x16 RGBA (alpha 0 = transparan)
    fn draw_sprite(&mut self, x: i32, y: i32, data: &[u8]) {
        for sy in 0..16usize {
            for sx in 0..16usize {
                let i = (sy * 16 + sx) * 4;
                if data[i + 3] == 0 {
                    continue;
                }
                self.put_pixel(x + sx as i32, y + sy as i32, [data[i], data[i + 1], data[i + 2], 255]);
            }
        }
    }
    
    fn put_pixel(&mut self, x: i32, y: i32, rgba: [u8; 4]) {
        if x >= 0 && x < WIDTH as i32 && y >= 0 && y < HEIGHT as i32 {
            let idx = ((y as usize) * WIDTH + (x as usize)) * 4;
            self.buffer[idx..idx + 4].copy_from_slice(&rgba);
        }
    }

    /// Opsi 4: garis Bresenham di framebuffer. dash > 0 = putus-putus.
    fn draw_line(&mut self, a: Vec2, b: Vec2, rgba: [u8; 4], dash: i32) {
        let (x0, y0) = (a.x.round() as i32, a.y.round() as i32);
        let (x1, y1) = (b.x.round() as i32, b.y.round() as i32);
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let (mut x, mut y) = (x0, y0);
        let mut i = 0;
        loop {
            if dash == 0 || (i / dash) % 2 == 0 {
                self.put_pixel(x, y, rgba);
            }
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
            i += 1;
        }
    }

    /// Opsi 4: garis penuh = vektor arah hadap d, garis putus = tepi kerucut pandang
    /// e = cos(fov/2) d +- sin(fov/2) d_perp, dengan d_perp = (-d.y, d.x) ortogonal terhadap d.
    fn draw_vision(&mut self, pos: Vec2, dir: Vec2, range: f32, fov: f32, seen: bool) {
        let c = pos.add(Vec2::new(8.0, 8.0));
        let d = dir.normalize();
        let perp = Vec2::new(-d.y, d.x);
        let half = fov * 0.5 * PI / 180.0;
        let (cos_h, sin_h) = (half.cos(), half.sin());
        let color = if seen { [255, 60, 60, 255] } else { [255, 235, 120, 255] };

        self.draw_line(c, c.add(d.scale(range)), color, 0);
        for sign in [1.0f32, -1.0f32] {
            let edge = d.scale(cos_h).add(perp.scale(sign * sin_h));
            self.draw_line(c, c.add(edge.scale(range)), color, 2);
        }
    }
    fn draw_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgba: [u8; 4]) {
        for dy in 0..h {
            for dx in 0..w {
                let (px, py) = (x + dx, y + dy);
                if px >= 0 && px < WIDTH as i32 && py >= 0 && py < HEIGHT as i32 {
                    let idx = ((py as usize) * WIDTH + (px as usize)) * 4;
                    self.buffer[idx..idx + 4].copy_from_slice(&rgba);
                }
            }
        }
    }

    fn render(&mut self) {
        for ty in 0..10 {
            for tx in 0..15 {
                let c = match MAP[ty][tx] {
                    1 => [45, 90, 55, 255],
                    2 => [165, 225, 250, 255],
                    3 => [70, 130, 210, 255],
                    _ => [130, 200, 100, 255],
                };
                self.draw_rect(tx as i32 * 16, ty as i32 * 16, 16, 16, c);
                                // Garis putih kecil sebagai penanda arah arus
                if MAP[ty][tx] == 3 {
                    self.draw_rect(tx as i32 * 16 + 3, ty as i32 * 16 + 7, 10, 2, [220, 240, 255, 255]);
                }
            }
        }
        // Opsi 4: garis vektor pandang kedua Trainer (digambar sebelum sprite)
        let seen1 = trainer_can_see(self.trainer_pos, self.trainer_dir, self.player_pos, T1_RANGE, T1_FOV);
        let seen2 = trainer_can_see(self.trainer2_pos, self.trainer2_dir, self.player_pos, T2_RANGE, T2_FOV);
        self.draw_vision(self.trainer_pos, self.trainer_dir, T1_RANGE, T1_FOV, seen1);
        self.draw_vision(self.trainer2_pos, self.trainer2_dir, T2_RANGE, T2_FOV, seen2);


        let (tx, ty) = (self.trainer_pos.x as i32, self.trainer_pos.y as i32);
        self.draw_sprite(tx, ty, TRAINER_SPRITE);
        // Indikator arah hadap Trainer
        let face_x = tx + 7 + (self.trainer_dir.x * 4.0) as i32;
        let face_y = ty + 7 + (self.trainer_dir.y * 4.0) as i32;
        self.draw_rect(face_x, face_y, 2, 2, [255, 235, 120, 255]);

        if self.spotted {
            self.draw_rect(tx + 6, ty - 12, 4, 8, [255, 50, 50, 255]);
            self.draw_rect(tx + 6, ty - 2, 4, 2, [255, 50, 50, 255]);
        }
        
        // Opsi 3: sprite Trainer kedua (ungu)
        let (t2x, t2y) = (self.trainer2_pos.x as i32, self.trainer2_pos.y as i32);
        self.draw_sprite(t2x, t2y, TRAINER2_SPRITE);
        let f2x = t2x + 7 + (self.trainer2_dir.x * 4.0) as i32;
        let f2y = t2y + 7 + (self.trainer2_dir.y * 4.0) as i32;
        self.draw_rect(f2x, f2y, 2, 2, [255, 235, 120, 255]);
        if seen2 {
            self.draw_rect(t2x + 6, t2y - 12, 4, 8, [255, 50, 50, 255]);
            self.draw_rect(t2x + 6, t2y - 2, 4, 2, [255, 50, 50, 255]);
        }

        self.draw_sprite(self.player_pos.x as i32, self.player_pos.y as i32, PLAYER_SPRITE);
        
        // Opsi 4: panah vektor kecepatan pemain
        if self.player_vel.norm() > 0.1 {
            let pc = self.player_pos.add(Vec2::new(8.0, 8.0));
            let tip = pc.add(self.player_vel.scale(VEL_ARROW_SCALE));
            self.draw_line(pc, tip, [255, 255, 255, 255], 0);
            self.draw_rect(tip.x.round() as i32 - 1, tip.y.round() as i32 - 1, 3, 3, [255, 255, 255, 255]);
        }
    }
}
