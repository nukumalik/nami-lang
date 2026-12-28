import math

SOLAR_MASS = 39.47841760435743
n = 5
steps = 100000
dt = 0.01

x = [0.0, 4.84143144246472090, 8.34336671824457987, 12.8943695621391310, 15.3796971148509165]
y = [0.0, -1.16032004402742839, 4.12479856412430479, -15.1111514016986312, -25.9193146099879641]
z = [0.0, -0.103622044471123109, -0.403523417114321381, -0.223307578892655734, 0.179258772950371181]
vx = [0.0, 0.6063263929958320, -1.0107743461787924, 1.0844588959220594, 0.9790907322438980]
vy = [0.0, 2.81198684491626, 1.8256623712304119, 0.8686214174011220, 0.5946989986476762]
vz = [0.0, -0.02521836165988763, 0.008415761376584154, -0.01083517822300894, -0.03475595550407810]
mass = [SOLAR_MASS, 0.037692670705860114, 0.011284182756455261, 0.0017237240570597112, 0.0020336868699246304]

px = sum(vx[i] * mass[i] for i in range(n))
py = sum(vy[i] * mass[i] for i in range(n))
pz = sum(vz[i] * mass[i] for i in range(n))
vx[0] = -px / SOLAR_MASS
vy[0] = -py / SOLAR_MASS
vz[0] = -pz / SOLAR_MASS

sqrt = math.sqrt
for _ in range(steps):
    for i in range(n):
        for j in range(i + 1, n):
            dx = x[i] - x[j]
            dy = y[i] - y[j]
            dz = z[i] - z[j]
            d2 = dx * dx + dy * dy + dz * dz
            dist = sqrt(d2)
            mag = dt / (d2 * dist)
            vx[i] -= dx * mass[j] * mag
            vy[i] -= dy * mass[j] * mag
            vz[i] -= dz * mass[j] * mag
            vx[j] += dx * mass[i] * mag
            vy[j] += dy * mass[i] * mag
            vz[j] += dz * mass[i] * mag
    for i in range(n):
        x[i] += dt * vx[i]
        y[i] += dt * vy[i]
        z[i] += dt * vz[i]

e = 0.0
for i in range(n):
    e += 0.5 * mass[i] * (vx[i] * vx[i] + vy[i] * vy[i] + vz[i] * vz[i])
    for j in range(i + 1, n):
        dx = x[i] - x[j]
        dy = y[i] - y[j]
        dz = z[i] - z[j]
        e -= (mass[i] * mass[j]) / sqrt(dx * dx + dy * dy + dz * dz)
print(f"{e:.6f}")
