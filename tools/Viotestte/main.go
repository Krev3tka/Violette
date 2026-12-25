package main

import (
	"fmt"
	"io/fs"
	"log"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
)

const TestPaths = "../../examples/"

var ExpectedErrors = map[string]string{
	"fail_breaking_bad.vio":      "found `break` outside of a loop",
	"fail_constatation.vio":      "couldn't assign again to const variable",
	"fail_if_expr_scoping.vio":       "found something undefined: `z`",
	"fail_having_too_many_labels_is_bad.vio": "Positional argument cannot follow named argument",
	"fail_if_no_else_expr.vio": "this `if` block needs an `else` branch",
	"fail_named_params.vio": "Unknown argument label `who`",
	"fail_not_full_return.vio":   "there's no `return` in every path",
	"fail_redefine_fun_vars.vio": "couldn't re-define",
	"fail_user_struct.vio":       "couldn't re-define",
	"fail_with_no_extend.vio":    "no method named `distance` found for type `Point`",
	"fail_changing_immutable_parameters.vio": "couldn't assign again to parameter variable `price`",
	"fail_sprouting_type_mismatch.vio": "found mismatched types",
	"fail_a_few_entry_points.vio": "program cannot have both top-level statements and a `main` function",
	"fail_abt_fields.vio": "struct `Color` possibly has no field named `yellow`",
	"fail_calling.vio": "`count` isn't callable cause it has `Int` type",
	"fail_operator_logic.vio": "operator `Add` cannot be applied to types `Int` and `String`",
	"fail_unknown_name.vio": "found something undefined: `Ponit`",
	"fail_arity_mismatch.vio": "function `mul_and_add` takes 2 arguments but only 1 were found",
	"fail_wrong_annotation.vio": "found mismatched types",
}

var ExpectedOutputs = map[string]string{
    "anonymous_functions.vio": "12\n-2\nFirst multiplier: 5\nSecond multiplier: 7\n35\n25",
    "array.vio": "1\n2\n3\n5",
    "binary_search.vio": "3",
	"bits.vio":            "452",
	"characteristics.vio":     "A\nя\n⼆",
	"double_inequality.vio": "x: 1",
	"defer.vio":  "1\n2\n3\n4",
	"destructuring.vio": "Div: 18\nMod: 3",
	"div_mod_tuples.vio": "8\n2",
	"escape_chars.vio": "Quotes: \"Hello, Violette!\"\nBackslash: \\",
	"extern_fun.vio":      "64\n8\n3",
	"extend_demo.vio":     "5",
	"factorial.vio":       "120\n1\n1",
	"fibonacci.vio":       "55",
	"field_assigning.vio": "15",
	"fizzbuzz.vio":        "1\n2\nfizz\n4\nbuzz\nfizz\n7\n8\nfizz\nbuzz\n11\nfizz\n13\n14\nfizzbuzz",
	"float_casting.vio":   "134\n542.96",
	"folding_with_generics.vio": "30",
	"funcs_with_assignment_syntax.vio": "7",
	"if_else.vio":         "36\n10.648\n361",
	"if_if_was_expr.vio":  "1\n-1\n0",
	"key_value_struct_generics.vio": "3",
	"labeled_tuple_elems.vio": "1\n9",
	"lambda_with_no_params_at_all.vio": "42\n42",
	"lambdas_like_in_haskell.vio": "10\n42",
	"long_expr_in_lambda.vio": "true",
	"match.vio": "Timeout\n400",
	"moduling.vio":        "17",
	"multiplication_table_via_ranges.vio": "1 2 3 4 5 6 7 8 9 \n" +
		"2 4 6 8 10 12 14 16 18 \n" +
		"3 6 9 12 15 18 21 24 27 \n" +
		"4 8 12 16 20 24 28 32 36 \n" +
		"5 10 15 20 25 30 35 40 45 \n" +
		"6 12 18 24 30 36 42 48 54 \n" +
		"7 14 21 28 35 42 49 56 63 \n" +
		"8 16 24 32 40 48 56 64 72 \n" +
		"9 18 27 36 45 54 63 72 81 ",
    "mutating_parameters.vio": "11\n2\n1",
    "mutual_recursion.vio": "true",
    "named_params.vio": "Hello, Alice from me\nHello, Alice from you",
    "non_binary_identity_(generics).vio": "42\nMe\ntrue",
    "operator_lambdas_without_literals.vio": "1.8\n78125\nHello, Violette",
    "pipelining_numbers.vio": "10\n-1",
	"point.vio":          "3.5",
	"response_variants.vio": "",
	"repeatition.vio": "i: 0\ni: 1\ni: 2\ni: 3\ni: 4\ni: 5",
	"section_pipelining.vio": "12",
	"slice_inside_tuple.vio": "3\n0th element of `rest`: 6\n2th element of `rest`: 9",
	"sprouting.vio":      "true",
	"square.vio":         "36",
	"string_concat.vio":  "Hello, Violette!",
	"to_be_continue.vio": "0\n1\n2\n3\n4\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16",
	"string_indexation.vio": "V\nDoes `Violette` start with `Vio`: true\nDoes `Violette` start with `Vim`: false\nDoes `Violette` ends with `lette`: true\nDoes `Violette` ends with `latte`: false",
	"string_to_numbers.vio": "65387\n375.28",
	"tuples_in_slice.vio": "ID: 1, Name: Alice\nID: 2, Name: Bob\nID: 3, Name: Charlie",
	"zero_init.vio":      "Bio: \n0",
}

var ansiRegex = regexp.MustCompile(`\x1b\[[0-9;]*[a-zA-Z]`)

func stripAnsi(str string) string {
	return ansiRegex.ReplaceAllString(str, "")
}

var testCases []TestCase

type TestCase struct {
	Path           string
	ExpectedError  string
	ExpectedOutput string
	IsNegativeTest bool
}

func runCompiler(filePath string) (string, error) {
	cmd := exec.Command("../../target/debug/violette", "run", filePath)

	output, err := cmd.CombinedOutput()

	cleanStr := stripAnsi(strings.TrimSpace(string(output)))

	return cleanStr, err
}

func WalkDirFunc(path string, d fs.DirEntry, err error) error {
	if err != nil {
		return err
	}

	if d.IsDir() {
		return nil
	}

	if filepath.Ext(path) == ".vio" {
		filename := filepath.Base(path)
		directory := filepath.Dir(path)

		if (strings.Contains(directory, "/benching") ||
		    strings.HasPrefix(filename, "bench_") ||
		    strings.Contains(directory, "/exams")) {
		    return nil
		}

		if filename == "input.vio" {
			return nil
		}

		isNegative := strings.Contains(path, "/invalid/") && strings.HasPrefix(filename, "fail_")

		expectedOutput, ok := ExpectedOutputs[filename]
		expectedErr, errOk := ExpectedErrors[filename]

		if !ok && !errOk {
			return fmt.Errorf("failed to find right output or error for %s", filename)
		}

		testCases = append(testCases, TestCase{
			Path:           path,
			ExpectedOutput: expectedOutput,
			ExpectedError:  expectedErr,
			IsNegativeTest: isNegative,
		})
	}

	return nil
}

func main() {
    buildCmd := exec.Command("cargo", "build", "--quiet")
	if err := buildCmd.Run(); err != nil {
		log.Fatalf("Failed to build Violette: %v", err)
	}

	err := filepath.WalkDir(TestPaths, WalkDirFunc)

	if err != nil {
		log.Fatalf("Walking Directories error: %v", err)
	}

	fmt.Printf("Running %d integration tests for Violette...\n", len(testCases))
	passed := 0

	for _, test := range testCases {
		output, err := runCompiler(test.Path)

		if test.IsNegativeTest {
			if !strings.Contains(output, test.ExpectedError) {
				log.Fatalf("[FAIL] Negative test %s failed.\nExpected error substring: %q\nGot output:\n%s",
					test.Path, test.ExpectedError, output)
			}
			fmt.Printf("  [PASS] %s (caught %q)\n", filepath.Base(test.Path), test.ExpectedError)
			passed++
		} else {
			if err != nil {
				log.Fatalf("[FAIL] Positive test %s failed to compile/run:\nErr: %v\nOutput:\n%s",
					test.Path, err, output)
			}

			if strings.TrimSpace(output) != strings.TrimSpace(test.ExpectedOutput) {
				log.Fatalf("[FAIL] Output mismatch for %s.\nExpected:\n%s\nGot:\n%s",
					test.Path, test.ExpectedOutput, output)
			}
			fmt.Printf("  [PASS] %s\n", filepath.Base(test.Path))
			passed++
		}
	}

	fmt.Printf("\nAll %d tests passed successfully\n", passed)
}
