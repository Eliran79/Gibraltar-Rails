#!/bin/bash
# Gibraltar-Rails Integration Test Runner
#
# Comprehensive test runner for Gibraltar-Rails integration tests
# Supports cross-platform testing, performance validation, and quality assurance

set -euo pipefail

# Configuration
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" &> /dev/null && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"
TEST_RESULTS_DIR="${PROJECT_ROOT}/test-results"
COVERAGE_DIR="${PROJECT_ROOT}/coverage"
PERFORMANCE_DIR="${PROJECT_ROOT}/performance-results"

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

# Test configuration
RUN_UNIT_TESTS=true
RUN_INTEGRATION_TESTS=true
RUN_PERFORMANCE_TESTS=true
RUN_E2E_TESTS=true
GENERATE_COVERAGE=true
RUN_QA_VALIDATION=true
PLATFORM_FILTER=""
TEST_FILTER=""
VERBOSE=false
PARALLEL=true
TIMEOUT=600

# Parse command line arguments
usage() {
    cat << EOF
Usage: $0 [OPTIONS]

Gibraltar-Rails Integration Test Runner

Options:
    -h, --help              Show this help message
    -v, --verbose           Enable verbose output
    --no-unit              Skip unit tests
    --no-integration       Skip integration tests  
    --no-performance       Skip performance tests
    --no-e2e               Skip end-to-end tests
    --no-coverage          Skip coverage generation
    --no-qa                Skip QA validation
    --no-parallel          Run tests sequentially
    --platform PLATFORM    Filter tests by platform (linux|macos|windows)
    --filter PATTERN       Run only tests matching pattern
    --timeout SECONDS      Set test timeout (default: 600)
    --clean                Clean previous test results

Examples:
    $0                              # Run all tests with default settings
    $0 --no-performance --verbose   # Skip performance tests, verbose output
    $0 --platform linux --filter cli  # Run only Linux CLI tests
    $0 --clean                      # Clean and run all tests

EOF
}

# Parse command line options
while [[ $# -gt 0 ]]; do
    case $1 in
        -h|--help)
            usage
            exit 0
            ;;
        -v|--verbose)
            VERBOSE=true
            shift
            ;;
        --no-unit)
            RUN_UNIT_TESTS=false
            shift
            ;;
        --no-integration)
            RUN_INTEGRATION_TESTS=false
            shift
            ;;
        --no-performance)
            RUN_PERFORMANCE_TESTS=false
            shift
            ;;
        --no-e2e)
            RUN_E2E_TESTS=false
            shift
            ;;
        --no-coverage)
            GENERATE_COVERAGE=false
            shift
            ;;
        --no-qa)
            RUN_QA_VALIDATION=false
            shift
            ;;
        --no-parallel)
            PARALLEL=false
            shift
            ;;
        --platform)
            PLATFORM_FILTER="$2"
            shift 2
            ;;
        --filter)
            TEST_FILTER="$2"
            shift 2
            ;;
        --timeout)
            TIMEOUT="$2"
            shift 2
            ;;
        --clean)
            echo -e "${BLUE}Cleaning previous test results...${NC}"
            rm -rf "$TEST_RESULTS_DIR" "$COVERAGE_DIR" "$PERFORMANCE_DIR"
            ;;
        *)
            echo -e "${RED}Unknown option: $1${NC}"
            usage
            exit 1
            ;;
    esac
done

# Logging functions
log_info() {
    echo -e "${BLUE}[INFO]${NC} $1"
}

log_success() {
    echo -e "${GREEN}[SUCCESS]${NC} $1"
}

log_warning() {
    echo -e "${YELLOW}[WARNING]${NC} $1"
}

log_error() {
    echo -e "${RED}[ERROR]${NC} $1"
}

# Setup functions
setup_directories() {
    log_info "Setting up test directories..."
    mkdir -p "$TEST_RESULTS_DIR" "$COVERAGE_DIR" "$PERFORMANCE_DIR"
}

check_prerequisites() {
    log_info "Checking prerequisites..."
    
    # Check Rust toolchain
    if ! command -v cargo &> /dev/null; then
        log_error "Cargo not found. Please install Rust toolchain."
        exit 1
    fi
    
    # Check for required tools
    local tools_missing=0
    
    if $GENERATE_COVERAGE && ! command -v cargo-llvm-cov &> /dev/null; then
        log_warning "cargo-llvm-cov not found. Install with: cargo install cargo-llvm-cov"
        GENERATE_COVERAGE=false
    fi
    
    if $RUN_PERFORMANCE_TESTS && ! command -v cargo-criterion &> /dev/null; then
        log_warning "cargo-criterion not found. Performance tests may not run optimally."
    fi
    
    # Check platform-specific dependencies
    case "$(uname -s)" in
        Linux*)
            if ! command -v notify-send &> /dev/null; then
                log_warning "notify-send not found. Some notification tests may be skipped."
            fi
            ;;
        Darwin*)
            # macOS has built-in notification support
            ;;
        MINGW*|CYGWIN*|MSYS*)
            # Windows testing
            ;;
    esac
    
    log_success "Prerequisites check complete"
}

build_project() {
    log_info "Building Gibraltar-Rails..."
    
    local build_args=()
    if $VERBOSE; then
        build_args+=(--verbose)
    fi
    
    if ! cargo build --release --all-features "${build_args[@]}"; then
        log_error "Build failed"
        exit 1
    fi
    
    log_success "Build completed successfully"
}

# Test execution functions
run_unit_tests() {
    if ! $RUN_UNIT_TESTS; then
        return 0
    fi
    
    log_info "Running unit tests..."
    
    local test_args=(--lib --all-features)
    if $VERBOSE; then
        test_args+=(--verbose)
    fi
    if [[ -n "$TEST_FILTER" ]]; then
        test_args+=("$TEST_FILTER")
    fi
    if $PARALLEL; then
        test_args+=(--jobs $(nproc 2>/dev/null || echo 4))
    else
        test_args+=(-- --test-threads=1)
    fi
    
    local output_file="$TEST_RESULTS_DIR/unit_tests.json"
    
    if timeout "$TIMEOUT" cargo test "${test_args[@]}" --format json > "$output_file" 2>&1; then
        log_success "Unit tests passed"
        return 0
    else
        log_error "Unit tests failed"
        if $VERBOSE; then
            cat "$output_file"
        fi
        return 1
    fi
}

run_integration_tests() {
    if ! $RUN_INTEGRATION_TESTS; then
        return 0
    fi
    
    log_info "Running integration tests..."
    
    local test_args=(--test '*integration*' --all-features)
    if $VERBOSE; then
        test_args+=(--verbose)
    fi
    if [[ -n "$TEST_FILTER" ]]; then
        test_args+=("$TEST_FILTER")
    fi
    if [[ -n "$PLATFORM_FILTER" ]]; then
        test_args+=(-- --test-threads=1)
    elif ! $PARALLEL; then
        test_args+=(-- --test-threads=1)
    fi
    
    local output_file="$TEST_RESULTS_DIR/integration_tests.json"
    
    # Set environment variables for integration tests
    export CLAUDERAILS_TEST_TIMEOUT="$TIMEOUT"
    export CLAUDERAILS_TEST_VERBOSE="$VERBOSE"
    if [[ -n "$PLATFORM_FILTER" ]]; then
        export CLAUDERAILS_TEST_PLATFORM="$PLATFORM_FILTER"
    fi
    
    if timeout "$TIMEOUT" cargo test "${test_args[@]}" --format json > "$output_file" 2>&1; then
        log_success "Integration tests passed"
        return 0
    else
        log_error "Integration tests failed"
        if $VERBOSE; then
            cat "$output_file"
        fi
        return 1
    fi
}

run_performance_tests() {
    if ! $RUN_PERFORMANCE_TESTS; then
        return 0
    fi
    
    log_info "Running performance tests and benchmarks..."
    
    # Run benchmark tests
    local benchmark_output="$PERFORMANCE_DIR/benchmarks"
    mkdir -p "$benchmark_output"
    
    log_info "  Running Criterion benchmarks..."
    if timeout "$TIMEOUT" cargo bench --bench streaming_benchmarks -- --output-format json > "$benchmark_output/streaming.json" 2>&1; then
        log_success "  Streaming benchmarks completed"
    else
        log_warning "  Streaming benchmarks failed or timed out"
    fi
    
    if timeout "$TIMEOUT" cargo bench --bench filesystem_benchmarks -- --output-format json > "$benchmark_output/filesystem.json" 2>&1; then
        log_success "  Filesystem benchmarks completed"
    else
        log_warning "  Filesystem benchmarks failed or timed out"
    fi
    
    if timeout "$TIMEOUT" cargo bench --bench pattern_benchmarks -- --output-format json > "$benchmark_output/patterns.json" 2>&1; then
        log_success "  Pattern benchmarks completed"
    else
        log_warning "  Pattern benchmarks failed or timed out"
    fi
    
    # Run performance integration tests
    log_info "  Running performance integration tests..."
    local perf_test_args=(--test '*performance*' --release --all-features)
    if $VERBOSE; then
        perf_test_args+=(--verbose)
    fi
    
    local perf_output="$TEST_RESULTS_DIR/performance_tests.json"
    
    if timeout "$TIMEOUT" cargo test "${perf_test_args[@]}" --format json > "$perf_output" 2>&1; then
        log_success "Performance integration tests passed"
        return 0
    else
        log_error "Performance integration tests failed"
        if $VERBOSE; then
            cat "$perf_output"
        fi
        return 1
    fi
}

run_e2e_tests() {
    if ! $RUN_E2E_TESTS; then
        return 0
    fi
    
    log_info "Running end-to-end tests..."
    
    local test_args=(--test '*e2e*' --test 'complete_integration_tests' --all-features)
    if $VERBOSE; then
        test_args+=(--verbose)
    fi
    if [[ -n "$TEST_FILTER" ]]; then
        test_args+=("$TEST_FILTER")
    fi
    
    # E2E tests should run sequentially for reliability
    test_args+=(-- --test-threads=1)
    
    local output_file="$TEST_RESULTS_DIR/e2e_tests.json"
    
    # Longer timeout for E2E tests
    local e2e_timeout=$((TIMEOUT * 2))
    
    if timeout "$e2e_timeout" cargo test "${test_args[@]}" --format json > "$output_file" 2>&1; then
        log_success "End-to-end tests passed"
        return 0
    else
        log_error "End-to-end tests failed"
        if $VERBOSE; then
            cat "$output_file"
        fi
        return 1
    fi
}

generate_coverage() {
    if ! $GENERATE_COVERAGE; then
        return 0
    fi
    
    log_info "Generating code coverage report..."
    
    # Generate coverage data
    local coverage_args=(--all-features --workspace)
    if [[ -n "$TEST_FILTER" ]]; then
        coverage_args+=(--tests "$TEST_FILTER")
    fi
    
    # Generate LCOV format for CI integration
    if timeout "$TIMEOUT" cargo llvm-cov "${coverage_args[@]}" --lcov --output-path "$COVERAGE_DIR/lcov.info"; then
        log_success "LCOV coverage report generated"
    else
        log_warning "LCOV coverage generation failed"
    fi
    
    # Generate HTML report for human viewing
    if timeout "$TIMEOUT" cargo llvm-cov "${coverage_args[@]}" --html --output-dir "$COVERAGE_DIR/html"; then
        log_success "HTML coverage report generated at $COVERAGE_DIR/html/index.html"
    else
        log_warning "HTML coverage generation failed"
    fi
    
    # Generate summary
    if cargo llvm-cov "${coverage_args[@]}" --summary-only > "$COVERAGE_DIR/summary.txt" 2>&1; then
        local coverage_percent=$(grep -oP '\d+\.\d+(?=%)' "$COVERAGE_DIR/summary.txt" | tail -1)
        
        if [[ -n "$coverage_percent" ]]; then
            log_info "Code coverage: ${coverage_percent}%"
            
            # Check against threshold
            if (( $(echo "$coverage_percent >= 90.0" | bc -l) )); then
                log_success "Coverage meets 90% requirement"
            else
                log_warning "Coverage ${coverage_percent}% below 90% requirement"
            fi
        fi
    fi
}

run_qa_validation() {
    if ! $RUN_QA_VALIDATION; then
        return 0
    fi
    
    log_info "Running quality assurance validation..."
    
    # Run security audit
    log_info "  Running security audit..."
    if cargo audit > "$TEST_RESULTS_DIR/security_audit.txt" 2>&1; then
        log_success "  Security audit passed"
    else
        log_warning "  Security audit found issues (see $TEST_RESULTS_DIR/security_audit.txt)"
    fi
    
    # Run Clippy for code quality
    log_info "  Running Clippy analysis..."
    if cargo clippy --all-features --all-targets -- -D warnings > "$TEST_RESULTS_DIR/clippy.txt" 2>&1; then
        log_success "  Clippy analysis passed"
    else
        log_warning "  Clippy found issues (see $TEST_RESULTS_DIR/clippy.txt)"
    fi
    
    # Check for unsafe code
    log_info "  Checking unsafe code usage..."
    local unsafe_count=$(find src -name "*.rs" -exec grep -c "unsafe" {} \; | awk '{sum += $1} END {print sum}')
    echo "Unsafe blocks found: $unsafe_count" > "$TEST_RESULTS_DIR/unsafe_count.txt"
    
    if [[ "$unsafe_count" -le 5 ]]; then
        log_success "  Unsafe code usage within acceptable limits ($unsafe_count blocks)"
    else
        log_warning "  High unsafe code usage: $unsafe_count blocks (threshold: 5)"
    fi
    
    # Dependency analysis
    log_info "  Analyzing dependencies..."
    cargo tree --format "{p} {l}" > "$TEST_RESULTS_DIR/dependencies.txt" 2>&1
    local dep_count=$(cargo tree --format "{p}" | wc -l)
    log_info "  Total dependencies: $dep_count"
    
    log_success "Quality assurance validation completed"
}

generate_report() {
    log_info "Generating comprehensive test report..."
    
    local report_file="$TEST_RESULTS_DIR/comprehensive_report.md"
    
    cat > "$report_file" << EOF
# Gibraltar-Rails Integration Test Report

**Generated:** $(date)
**Platform:** $(uname -s) $(uname -r)
**Rust Version:** $(rustc --version)

## Test Execution Summary

EOF
    
    # Add test results
    if $RUN_UNIT_TESTS; then
        echo "### Unit Tests" >> "$report_file"
        if [[ -f "$TEST_RESULTS_DIR/unit_tests.json" ]]; then
            echo "- ✅ Unit tests completed" >> "$report_file"
        else
            echo "- ❌ Unit tests failed or skipped" >> "$report_file"
        fi
        echo "" >> "$report_file"
    fi
    
    if $RUN_INTEGRATION_TESTS; then
        echo "### Integration Tests" >> "$report_file"
        if [[ -f "$TEST_RESULTS_DIR/integration_tests.json" ]]; then
            echo "- ✅ Integration tests completed" >> "$report_file"
        else
            echo "- ❌ Integration tests failed or skipped" >> "$report_file"
        fi
        echo "" >> "$report_file"
    fi
    
    if $RUN_PERFORMANCE_TESTS; then
        echo "### Performance Tests" >> "$report_file"
        if [[ -d "$PERFORMANCE_DIR/benchmarks" ]]; then
            echo "- ✅ Performance benchmarks completed" >> "$report_file"
        else
            echo "- ❌ Performance tests failed or skipped" >> "$report_file"
        fi
        echo "" >> "$report_file"
    fi
    
    if $RUN_E2E_TESTS; then
        echo "### End-to-End Tests" >> "$report_file"
        if [[ -f "$TEST_RESULTS_DIR/e2e_tests.json" ]]; then
            echo "- ✅ E2E tests completed" >> "$report_file"
        else
            echo "- ❌ E2E tests failed or skipped" >> "$report_file"
        fi
        echo "" >> "$report_file"
    fi
    
    # Add coverage information
    if $GENERATE_COVERAGE && [[ -f "$COVERAGE_DIR/summary.txt" ]]; then
        echo "### Code Coverage" >> "$report_file"
        echo "\`\`\`" >> "$report_file"
        cat "$COVERAGE_DIR/summary.txt" >> "$report_file"
        echo "\`\`\`" >> "$report_file"
        echo "" >> "$report_file"
    fi
    
    # Add QA results
    if $RUN_QA_VALIDATION; then
        echo "### Quality Assurance" >> "$report_file"
        
        if [[ -f "$TEST_RESULTS_DIR/security_audit.txt" ]]; then
            echo "- Security audit results available" >> "$report_file"
        fi
        
        if [[ -f "$TEST_RESULTS_DIR/clippy.txt" ]]; then
            echo "- Code quality analysis completed" >> "$report_file"
        fi
        
        if [[ -f "$TEST_RESULTS_DIR/unsafe_count.txt" ]]; then
            echo "- Unsafe code analysis: $(cat "$TEST_RESULTS_DIR/unsafe_count.txt")" >> "$report_file"
        fi
        
        echo "" >> "$report_file"
    fi
    
    echo "## Files Generated" >> "$report_file"
    echo "" >> "$report_file"
    find "$TEST_RESULTS_DIR" "$COVERAGE_DIR" "$PERFORMANCE_DIR" -type f 2>/dev/null | while read -r file; do
        echo "- \`$file\`" >> "$report_file"
    done
    
    log_success "Comprehensive report generated: $report_file"
}

# Main execution
main() {
    local start_time=$(date +%s)
    local exit_code=0
    
    echo "======================================================================"
    echo "Gibraltar-Rails Integration Test Suite"
    echo "======================================================================"
    echo ""
    
    log_info "Starting test execution with configuration:"
    echo "  Unit Tests: $RUN_UNIT_TESTS"
    echo "  Integration Tests: $RUN_INTEGRATION_TESTS"
    echo "  Performance Tests: $RUN_PERFORMANCE_TESTS"
    echo "  E2E Tests: $RUN_E2E_TESTS"
    echo "  Coverage Generation: $GENERATE_COVERAGE"
    echo "  QA Validation: $RUN_QA_VALIDATION"
    echo "  Platform Filter: ${PLATFORM_FILTER:-'all'}"
    echo "  Test Filter: ${TEST_FILTER:-'all'}"
    echo "  Parallel Execution: $PARALLEL"
    echo "  Timeout: ${TIMEOUT}s"
    echo ""
    
    # Setup
    setup_directories
    check_prerequisites
    
    # Change to project root
    cd "$PROJECT_ROOT"
    
    # Build project
    build_project || exit_code=1
    
    # Run test suites
    run_unit_tests || exit_code=1
    run_integration_tests || exit_code=1
    run_performance_tests || exit_code=1
    run_e2e_tests || exit_code=1
    
    # Generate coverage and reports
    generate_coverage
    run_qa_validation
    generate_report
    
    # Summary
    local end_time=$(date +%s)
    local duration=$((end_time - start_time))
    
    echo ""
    echo "======================================================================"
    echo "Test Execution Complete"
    echo "======================================================================"
    echo "Duration: ${duration}s"
    echo "Results: $TEST_RESULTS_DIR"
    echo "Coverage: $COVERAGE_DIR"
    echo "Performance: $PERFORMANCE_DIR"
    echo ""
    
    if [[ $exit_code -eq 0 ]]; then
        log_success "All tests passed successfully!"
    else
        log_error "Some tests failed. Check the results for details."
    fi
    
    exit $exit_code
}

# Run main function
main "$@"