// large <out dir>: large scripts of several shapes for the performance comparison
use std::fmt::Write;
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let save = |name: &str, s: String| {
        println!("{name}: {} lines", s.lines().count());
        std::fs::write(format!("{dir}/{name}.lua"), s).unwrap();
    };
    // A long script like those of the games: many functions with long if chains
    let mut s = String::new();
    for f in 0..200 {
        let _ = writeln!(s, "function Enemy{f}Battle_Activate(ai, goal)\n    local actPerArr = {{}}\n    local actFuncArr = {{}}\n    local distToEne = ai:GetDist(TARGET_ENE_0)\n    local hprate = ai:GetHpRate(TARGET_SELF)");
        for i in 0..8 {
            let _ = writeln!(s, "    {} distToEne >= {} and hprate < 0.{} then\n        actPerArr[1] = {}\n        actPerArr[2] = {}\n        actPerArr[3] = 0\n    ", if i == 0 { "if" } else { "elseif" }, 20 - i, i + 1, i * 3, 100 - i);
        }
        let _ = writeln!(s, "    else\n        actPerArr[1] = 100\n    end\n    for i = 1, 10 do\n        if actPerArr[i] == nil then\n            actPerArr[i] = i * 2 + hprate\n        end\n    end\n    actFuncArr[1] = REGIST_FUNC(ai, goal, Enemy{f}_Act01, actPerArr)\n    Common_Battle_Activate(ai, goal, actPerArr, actFuncArr, ActAfter)\n    return true\nend\n");
    }
    save("functions", s);
    // One function
    let mut s = String::from("function F(ai, goal)\n    local a = ai:Get(1)\n    local b = ai:Get(2)\n");
    for i in 0..2000 {
        let _ = writeln!(s, "    if a > {} then\n        b = b + goal:AddSubGoal(GOAL_{}, 10, a, \"x{}\")\n    else\n        a = b * {}\n    end", i % 300, i % 50, i % 400, i % 7);
    }
    save("one_function", s + "end\n");
    // No branches
    let mut s = String::from("function F(ai, goal)\n    local a = ai:Get(1)\n    local b = ai:Get(2)\n");
    for i in 0..10000 {
        let _ = writeln!(s, "    b = a.x{} + goal:Next(b, {})", i % 90, i % 100);
    }
    save("straight", s + "end\n");
    // One long chain
    let mut s = String::from("function F(ai, goal)\n    local a = ai:Get(1)\n");
    for i in 0..3300 {
        let _ = writeln!(s, "    {} a == {i} then\n        ai:Act{}(goal)", if i == 0 { "if" } else { "elseif" }, i % 100);
    }
    save("chain", s + "    end\nend\n");
    // A table
    let mut s = String::from("Table = {\n");
    for i in 0..10000 {
        let _ = writeln!(s, "    {{{i}, \"n{i}\", x = {}}},", i % 9);
    }
    save("table", s + "}\n");
    // Nested loops and conditions
    let mut s = String::from("function F(ai, goal)\n    local a = ai:Get(1)\n");
    for i in 0..700 {
        let _ = writeln!(s, "    for i = 1, {i} do\n        local c = a[i]\n        while c < {i} do\n            c = c + 1\n            if ai:Is(c) and c ~= 3 or a[c] then\n                a[c] = {{c, i}}\n                break\n            end\n        end\n        for k, v in pairs(a) do\n            goal:Add(k, v, c)\n        end\n    end\n    a = ai:Get({i})");
    }
    save("loops", s + "end\n");
}
