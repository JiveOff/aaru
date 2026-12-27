// SPDX-License-Identifier: AGPL-3.0-or-later
//
// Plays simulator configs once each and prints the buttons pressed.
//
// Built by tools/build_rotations.py inside a clone of the KQM edition of gcsim.
// Reads one JSON object per line, {"id", "config"}, and answers in the same way:
// {"id", "error"} or {"id", "characters", "actions": [[frame, character, button]]}.
package main

import (
	"bufio"
	"encoding/json"
	"fmt"
	"os"
	"strconv"
	"strings"
	"time"

	"github.com/genshinsim/gcsim/pkg/core/action"
	"github.com/genshinsim/gcsim/pkg/core/event"
	"github.com/genshinsim/gcsim/pkg/gcs/ast"
	"github.com/genshinsim/gcsim/pkg/gcs/eval"
	"github.com/genshinsim/gcsim/pkg/simulation"
	"github.com/genshinsim/gcsim/pkg/simulator"
)

// Always the same draw, so that two builds of the catalogue can be compared.
const seed = 1

// Some configs never end.
const patience = 20 * time.Second

type input struct {
	ID     string `json:"id"`
	Config string `json:"config"`
}

type output struct {
	ID         string   `json:"id"`
	Error      string   `json:"error,omitempty"`
	Characters []string `json:"characters,omitempty"`
	Actions    [][3]any `json:"actions,omitempty"`
}

func play(in input) (out output) {
	out.ID = in.ID
	defer func() {
		if r := recover(); r != nil {
			out = output{ID: in.ID, Error: fmt.Sprint(r)}
		}
	}()
	fail := func(err error) output { return output{ID: in.ID, Error: err.Error()} }

	file := ast.NewFile()
	config, script, err := simulator.Parse(file, in.Config)
	if err != nil {
		return fail(err)
	}
	core, err := simulation.NewCore(seed, false, config)
	if err != nil {
		return fail(err)
	}
	evaluator, err := eval.NewEvaluator(file, script, core)
	if err != nil {
		return fail(err)
	}
	sim, err := simulation.New(config, evaluator, core)
	if err != nil {
		return fail(err)
	}

	hits := 0
	core.Events.Subscribe(event.OnActionExec, func(args ...any) {
		who, kind := args[0].(int), args[1].(action.Action)
		params, _ := args[2].(map[string]int)
		button := ""
		switch kind {
		case action.ActionAttack:
			hits++
			button = "N" + strconv.Itoa(hits)
			// The string starts over after its last hit.
			if core.Player.ByIndex(who).NextNormalCounter() == 1 {
				hits = 0
			}
		case action.ActionCharge, action.ActionAim:
			button = "C"
		case action.ActionHighPlunge, action.ActionLowPlunge:
			button = "P"
		case action.ActionSkill:
			button = "E"
			if params["hold"] > 0 {
				button = "hE"
			}
		case action.ActionBurst:
			button = "Q"
		case action.ActionDash:
			button = "D"
		case action.ActionJump:
			button = "J"
		}
		if kind != action.ActionAttack {
			hits = 0
		}
		if button != "" {
			out.Actions = append(out.Actions, [3]any{core.F, who, button})
		}
	}, "aaru-rotations")
	if _, err := sim.Run(); err != nil {
		return fail(err)
	}
	for _, c := range core.Player.Chars() {
		out.Characters = append(out.Characters, c.Base.Key.String())
	}
	return out
}

func main() {
	// The simulator reports config errors on the standard output.
	answers := bufio.NewWriter(os.Stdout)
	os.Stdout = os.Stderr
	defer answers.Flush()

	lines := bufio.NewScanner(os.Stdin)
	lines.Buffer(nil, 16<<20)
	for lines.Scan() {
		var in input
		if err := json.Unmarshal(lines.Bytes(), &in); err != nil {
			fmt.Fprintln(os.Stderr, err)
			os.Exit(1)
		}
		done := make(chan output, 1)
		go func() { done <- play(in) }()
		out := output{ID: in.ID, Error: "never ends"}
		select {
		case out = <-done:
		case <-time.After(patience):
		}
		out.Error = strings.TrimSpace(out.Error)
		line, _ := json.Marshal(out)
		answers.Write(append(line, '\n'))
	}
}
