use std::collections::HashMap;
use std::time::Instant;

use serde_json::{json, Value};

use crate::models::Parcel;

#[derive(Clone, Copy)]
struct WorkTeam {
    id: &'static str,
    name: &'static str,
    ha_per_day: f64,
    cost_per_day_brl: f64,
    env_impact_per_day: f64,
}

#[derive(Clone)]
struct FieldTask {
    id: String,
    parcel_id: String,
    parcel_name: String,
    task_type: &'static str,
    description: String,
    area_ha: f64,
    urgency: u8,
}

const TEAMS: [WorkTeam; 3] = [
    WorkTeam {
        id: "eq_rapida",
        name: "Equipe Mecanizada Alta Vazao",
        ha_per_day: 5.5,
        cost_per_day_brl: 1950.0,
        env_impact_per_day: 2.8,
    },
    WorkTeam {
        id: "eq_padrao",
        name: "Equipe Mista Padrao",
        ha_per_day: 3.4,
        cost_per_day_brl: 1280.0,
        env_impact_per_day: 1.8,
    },
    WorkTeam {
        id: "eq_eco",
        name: "Equipe Seletiva Baixo Impacto",
        ha_per_day: 2.1,
        cost_per_day_brl: 1480.0,
        env_impact_per_day: 0.85,
    },
];

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn r1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn evaluate(tasks: &[FieldTask], team_idxs: &[usize], priority: &str) -> (f64, f64, f64, f64, Vec<Value>) {
    let mut team_days: HashMap<&'static str, f64> = TEAMS.iter().map(|t| (t.id, 0.0)).collect();
    let mut total_cost = 0.0;
    let mut total_env = 0.0;
    let mut schedule = Vec::with_capacity(tasks.len());

    for (task, &ti) in tasks.iter().zip(team_idxs.iter()) {
        let team = TEAMS[ti];
        let dur = r2(task.area_ha / team.ha_per_day);
        let start = r2(*team_days.get(team.id).unwrap_or(&0.0));
        let end = r2(start + dur);
        team_days.insert(team.id, end);
        let cost = r2(dur * team.cost_per_day_brl);
        let env = r2(dur * team.env_impact_per_day);
        total_cost += cost;
        total_env += env;
        schedule.push(json!({
            "task_id": task.id,
            "parcel_id": task.parcel_id,
            "parcel_name": task.parcel_name,
            "task_type": task.task_type,
            "description": task.description,
            "team_id": team.id,
            "team_name": team.name,
            "start_day": start,
            "end_day": end,
            "duration_days": dur,
            "economic_cost_brl": cost,
            "environmental_score": env,
        }));
    }

    let makespan = r2(team_days.values().copied().fold(0.0_f64, f64::max));
    let score = match priority {
        "time" => makespan * 100.0 + total_cost * 0.004 + total_env * 2.0,
        "environment" => total_env * 80.0 + makespan * 3.0 + total_cost * 0.002,
        _ => makespan * 28.0 + total_cost * 0.015 + total_env * 12.0,
    };

    (score, makespan, r2(total_cost), r2(total_env), schedule)
}

pub fn optimize_schedule(parcels: &[Parcel], priority: &str) -> Value {
    let t0 = Instant::now();

    let mut tasks: Vec<FieldTask> = parcels
        .iter()
        .map(|p| {
            if p.disease_pct >= 5.0 {
                FieldTask {
                    id: format!("T-{}-SAN", p.id),
                    parcel_id: p.id.clone(),
                    parcel_name: p.name.clone(),
                    task_type: "pulverizacao",
                    description: format!("Pulverização localizada e manejo de copa ({}% sintomas)", p.disease_pct),
                    area_ha: p.area_ha,
                    urgency: if p.disease_pct >= 10.0 { 1 } else { 2 },
                }
            } else {
                FieldTask {
                    id: format!("T-{}-COL", p.id),
                    parcel_id: p.id.clone(),
                    parcel_name: p.name.clone(),
                    task_type: "colheita",
                    description: format!("Colheita seletiva / monitoramento de maturação ({})", p.cultivar),
                    area_ha: p.area_ha,
                    urgency: if p.maturity_stage >= 4 { 2 } else { 3 },
                }
            }
        })
        .collect();

    tasks.sort_by(|a, b| {
        a.urgency
            .cmp(&b.urgency)
            .then_with(|| b.area_ha.partial_cmp(&a.area_ha).unwrap_or(std::cmp::Ordering::Equal))
    });

    // 1. First Fit
    let mut assign: Vec<usize> = Vec::with_capacity(tasks.len());
    for i in 0..tasks.len() {
        let mut best_ti = 1usize;
        let mut best_score = f64::INFINITY;
        for ti in 0..TEAMS.len() {
            assign.push(ti);
            let (sc, ..) = evaluate(&tasks[..=i], &assign, priority);
            if sc < best_score {
                best_score = sc;
                best_ti = ti;
            }
            assign.pop();
        }
        assign.push(best_ti);
    }

    // 2. Local Search
    let (mut best_score, mut best_ms, mut best_cost, mut best_env, mut best_sched) =
        evaluate(&tasks, &assign, priority);
    let mut improved = true;
    let mut iterations = 0usize;

    while improved && iterations < 40 {
        improved = false;
        iterations += 1;
        for i in 0..assign.len() {
            let cur = assign[i];
            for alt in 0..TEAMS.len() {
                if alt == cur {
                    continue;
                }
                assign[i] = alt;
                let (sc, ms, c, e, sched) = evaluate(&tasks, &assign, priority);
                if sc + 1e-6 < best_score {
                    best_score = sc;
                    best_ms = ms;
                    best_cost = c;
                    best_env = e;
                    best_sched = sched;
                    improved = true;
                } else {
                    assign[i] = cur;
                }
            }
        }
    }

    let base_assign = vec![1usize; tasks.len()];
    let (_, base_ms, base_cost, base_env, _) = evaluate(&tasks, &base_assign, "balanced");
    let elapsed_us = t0.elapsed().as_micros();

    let delta = |val: f64, base: f64| -> f64 { r1(((val - base) / base.max(0.01)) * 100.0) };

    json!({
        "algorithm": "First Fit + Local Search nativo em Rust (inspirado em Fabregat et al., 2023 — VitiGEOSS)",
        "priority": priority,
        "local_search_iterations": iterations,
        "elapsed_us": elapsed_us,
        "summary": {
            "makespan_days": best_ms,
            "total_economic_cost_brl": best_cost,
            "total_environmental_index": best_env,
            "delta_vs_baseline_pct": {
                "time_pct": delta(best_ms, base_ms),
                "cost_pct": delta(best_cost, base_cost),
                "environment_pct": delta(best_env, base_env),
            },
        },
        "baseline_reference": {
            "makespan_days": base_ms,
            "total_economic_cost_brl": base_cost,
            "total_environmental_index": base_env,
        },
        "schedule": best_sched,
    })
}
