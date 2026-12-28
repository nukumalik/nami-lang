const SOLAR_MASS: f64 = 39.47841760435743;

fn main() {
    let n = 5;
    let steps = 100_000;
    let dt = 0.01_f64;

    let mut x = [0.0, 4.84143144246472090, 8.34336671824457987, 12.8943695621391310, 15.3796971148509165];
    let mut y = [0.0, -1.16032004402742839, 4.12479856412430479, -15.1111514016986312, -25.9193146099879641];
    let mut z = [0.0, -0.103622044471123109, -0.403523417114321381, -0.223307578892655734, 0.179258772950371181];
    let mut vx = [0.0, 0.6063263929958320, -1.0107743461787924, 1.0844588959220594, 0.9790907322438980];
    let mut vy = [0.0, 2.81198684491626, 1.8256623712304119, 0.8686214174011220, 0.5946989986476762];
    let mut vz = [0.0, -0.02521836165988763, 0.008415761376584154, -0.01083517822300894, -0.03475595550407810];
    let mass = [SOLAR_MASS, 0.037692670705860114, 0.011284182756455261, 0.0017237240570597112, 0.0020336868699246304];

    let mut px = 0.0;
    let mut py = 0.0;
    let mut pz = 0.0;
    for i in 0..n {
        px += vx[i] * mass[i];
        py += vy[i] * mass[i];
        pz += vz[i] * mass[i];
    }
    vx[0] = -px / SOLAR_MASS;
    vy[0] = -py / SOLAR_MASS;
    vz[0] = -pz / SOLAR_MASS;

    for _ in 0..steps {
        for i in 0..n {
            for j in (i + 1)..n {
                let dx = x[i] - x[j];
                let dy = y[i] - y[j];
                let dz = z[i] - z[j];
                let d2: f64 = dx * dx + dy * dy + dz * dz;
                let dist = d2.sqrt();
                let mag = dt / (d2 * dist);
                vx[i] -= dx * mass[j] * mag;
                vy[i] -= dy * mass[j] * mag;
                vz[i] -= dz * mass[j] * mag;
                vx[j] += dx * mass[i] * mag;
                vy[j] += dy * mass[i] * mag;
                vz[j] += dz * mass[i] * mag;
            }
        }
        for i in 0..n {
            x[i] += dt * vx[i];
            y[i] += dt * vy[i];
            z[i] += dt * vz[i];
        }
    }

    let mut e = 0.0;
    for i in 0..n {
        e += 0.5 * mass[i] * (vx[i] * vx[i] + vy[i] * vy[i] + vz[i] * vz[i]);
        for j in (i + 1)..n {
            let dx = x[i] - x[j];
            let dy = y[i] - y[j];
            let dz = z[i] - z[j];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            e -= (mass[i] * mass[j]) / dist;
        }
    }
    println!("{e:.6}");
}
