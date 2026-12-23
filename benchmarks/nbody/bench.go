package main

import (
	"fmt"
	"math"
)

const solarMass = 39.47841760435743

func main() {
	const n = 5
	const steps = 100000
	const dt = 0.01

	x := [5]float64{0.0, 4.84143144246472090, 8.34336671824457987, 12.8943695621391310, 15.3796971148509165}
	y := [5]float64{0.0, -1.16032004402742839, 4.12479856412430479, -15.1111514016986312, -25.9193146099879641}
	z := [5]float64{0.0, -0.103622044471123109, -0.403523417114321381, -0.223307578892655734, 0.179258772950371181}
	vx := [5]float64{0.0, 0.6063263929958320, -1.0107743461787924, 1.0844588959220594, 0.9790907322438980}
	vy := [5]float64{0.0, 2.81198684491626, 1.8256623712304119, 0.8686214174011220, 0.5946989986476762}
	vz := [5]float64{0.0, -0.02521836165988763, 0.008415761376584154, -0.01083517822300894, -0.03475595550407810}
	mass := [5]float64{solarMass, 0.037692670705860114, 0.011284182756455261, 0.0017237240570597112, 0.0020336868699246304}

	px, py, pz := 0.0, 0.0, 0.0
	for i := 0; i < n; i++ {
		px += vx[i] * mass[i]
		py += vy[i] * mass[i]
		pz += vz[i] * mass[i]
	}
	vx[0] = -px / solarMass
	vy[0] = -py / solarMass
	vz[0] = -pz / solarMass

	for s := 0; s < steps; s++ {
		for i := 0; i < n; i++ {
			for j := i + 1; j < n; j++ {
				dx := x[i] - x[j]
				dy := y[i] - y[j]
				dz := z[i] - z[j]
				d2 := dx*dx + dy*dy + dz*dz
				dist := math.Sqrt(d2)
				mag := dt / (d2 * dist)
				vx[i] -= dx * mass[j] * mag
				vy[i] -= dy * mass[j] * mag
				vz[i] -= dz * mass[j] * mag
				vx[j] += dx * mass[i] * mag
				vy[j] += dy * mass[i] * mag
				vz[j] += dz * mass[i] * mag
			}
		}
		for i := 0; i < n; i++ {
			x[i] += dt * vx[i]
			y[i] += dt * vy[i]
			z[i] += dt * vz[i]
		}
	}

	e := 0.0
	for i := 0; i < n; i++ {
		e += 0.5 * mass[i] * (vx[i]*vx[i] + vy[i]*vy[i] + vz[i]*vz[i])
		for j := i + 1; j < n; j++ {
			dx := x[i] - x[j]
			dy := y[i] - y[j]
			dz := z[i] - z[j]
			dist := math.Sqrt(dx*dx + dy*dy + dz*dz)
			e -= (mass[i] * mass[j]) / dist
		}
	}
	fmt.Printf("%.6f\n", e)
}
