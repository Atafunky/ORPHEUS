use super::*;

/// Static terrain response declared by the shared volley configuration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TerrainRebound {
    pub(super) limit: u32,
    pub(super) rebound_wall: bool,
    pub(super) rebound_floor: bool,
    pub(super) rebound_ceiling: bool,
    pub(super) rebound_actor: bool,
    normal_retention: f64,
    tangent_retention: f64,
    sideways_retention: f64,
    uphill_retention: f64,
    tangent_loss: f64,
    sideways_loss: f64,
    uphill_loss: f64,
    downhill_loss: f64,
}

impl TerrainRebound {
    pub(crate) fn off_actors(&self) -> bool {
        self.rebound_actor
    }

    pub(super) fn from_authored(
        config: Option<&Json>,
        evaluate: &mut impl FnMut(&Json) -> Result<Value, EvalError>,
    ) -> Result<Option<Self>, EvalError> {
        let Some(config) = config.filter(|config| config["$"] == "STU_3FE1A93B") else {
            return Ok(None);
        };
        let rebound_wall = config
            .get("m_D9EFD182")
            .filter(|config| !config.is_null())
            .map(|v| evaluate(v).map(|val| crate::script_expr::truthy(&val)))
            .transpose()?
            .unwrap_or(false);
        let rebound_floor = match config.get("m_8BCA0BAF") {
            None => rebound_wall,
            Some(v) if v.is_null() => false,
            Some(v) => crate::script_expr::truthy(&evaluate(v)?),
        };
        let rebound_ceiling = match config.get("m_E94D94BA") {
            None => rebound_wall,
            Some(v) if v.is_null() => false,
            Some(v) => crate::script_expr::truthy(&evaluate(v)?),
        };
        let rebound_actor = match config.get("m_DF0FE3D5").filter(|v| !v.is_null()) {
            None => false,
            Some(v) => crate::script_expr::truthy(&evaluate(v)?),
        };
        if !rebound_wall && !rebound_floor && !rebound_ceiling && !rebound_actor {
            return Ok(None);
        }
        // Storm Arrows leave the count unset: an enabled rebound then happens once.
        let limit = match config.get("m_360294F0").filter(|v| !v.is_null()) {
            None => 1,
            Some(v) => {
                let Value::Integer(limit) = evaluate(v)? else {
                    return Err(EvalError::MalformedConfig("projectile rebound count"));
                };
                u32::try_from(limit)
                    .map_err(|_| EvalError::MalformedConfig("projectile rebound count"))?
            }
        };
        let normal_retention = authored_number(config.get("m_0D20DAFD"), 1.0, evaluate)?;
        let tangent_retention = authored_number(config.get("m_C29D35E8"), 1.0, evaluate)?;
        let sideways_retention = authored_number(config.get("m_2F054D7D"), 1.0, evaluate)?;
        let uphill_retention = authored_number(config.get("m_A28234C2"), 1.0, evaluate)?;
        let tangent_loss = authored_number(config.get("m_CE33458D"), 0.0, evaluate)? * 0.016;
        let sideways_loss = authored_number(config.get("m_F28BB504"), 0.0, evaluate)? * 0.016;
        let uphill_loss = authored_number(config.get("m_7D58A06F"), 0.0, evaluate)? * 0.016;
        let downhill_loss = authored_number(config.get("m_446C07E6"), 0.0, evaluate)? * 0.016;
        if [
            normal_retention,
            tangent_retention,
            sideways_retention,
            uphill_retention,
        ]
        .into_iter()
        .any(|retention| !(0.0..=1.0).contains(&retention))
            || [tangent_loss, sideways_loss, uphill_loss, downhill_loss]
                .into_iter()
                .any(|loss| !loss.is_finite() || loss < 0.0)
        {
            return Err(EvalError::MalformedConfig(
                "projectile rebound coefficients",
            ));
        }
        Ok(Some(Self {
            limit,
            rebound_wall,
            rebound_floor,
            rebound_ceiling,
            rebound_actor,
            normal_retention,
            tangent_retention,
            sideways_retention,
            uphill_retention,
            tangent_loss,
            sideways_loss,
            uphill_loss,
            downhill_loss,
        }))
    }

    pub(super) fn reflect(self, incident: Vec3, normal: Vec3) -> Vec3 {
        let approach = incident[0] * normal[0] + incident[1] * normal[1] + incident[2] * normal[2];
        if approach >= 0.0 {
            return incident;
        }
        let mut tangent = along(incident, normal, -approach);
        let original_upward = tangent[1];
        let projected_up = along([0.0, 1.0, 0.0], normal, -normal[1]);
        let up_length = norm(projected_up);
        let up = if up_length > EPSILON {
            projected_up.map(|axis| axis / up_length)
        } else {
            [0.0, 1.0, 0.0]
        };
        let shrink = |vector: Vec3, loss: f64| {
            let speed = norm(vector);
            let scale = if speed > 0.0 {
                (1.0 - loss / speed).max(0.0)
            } else {
                0.0
            };
            vector.map(|axis| axis * scale)
        };
        let dot =
            |left: Vec3, right: Vec3| left.into_iter().zip(right).map(|(a, b)| a * b).sum::<f64>();
        let has_sideways = |vector: Vec3| norm(vector) - vector[1].abs() > 0.004;
        tangent = shrink(tangent, self.tangent_loss);
        if self.sideways_loss > 0.0 && has_sideways(tangent) {
            let vertical = dot(tangent, up);
            let sideways = shrink(along(tangent, up, -vertical), self.sideways_loss);
            tangent = along(sideways, up, vertical);
        }
        let vertical = dot(tangent, up);
        let loss = if original_upward > 0.0 {
            self.uphill_loss
        } else if original_upward < 0.0 {
            self.downhill_loss
        } else {
            0.0
        };
        let after_loss = vertical.signum() * (vertical.abs() - loss).max(0.0);
        tangent = along(tangent, up, after_loss - vertical);
        tangent = tangent.map(|axis| axis * self.tangent_retention);
        if has_sideways(tangent) {
            let vertical = dot(tangent, up);
            tangent = along(
                along(tangent, up, -vertical).map(|axis| axis * self.sideways_retention),
                up,
                vertical,
            );
        }
        if original_upward > 0.0 {
            let vertical = dot(tangent, up);
            tangent = along(tangent, up, vertical * (self.uphill_retention - 1.0));
        }
        along(tangent, normal, -approach * self.normal_retention)
    }
}
