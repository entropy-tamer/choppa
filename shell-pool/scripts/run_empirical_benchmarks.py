#!/usr/bin/env python3
"""Run empirical benchmarks comparing shell-pool daemon vs bash -c invocation."""

import socket
import json
import subprocess
import time
import statistics
from typing import List, Tuple

DAEMON_SOCKET = "/run/user/1000/shell-pool.sock"

def daemon_execute(command: str, args: List[str]) -> Tuple[float, bool]:
    """Execute command via daemon and return time and success."""
    start = time.perf_counter()
    
    try:
        sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        sock.connect(DAEMON_SOCKET)
        
        request = {
            "jsonrpc": "2.0",
            "method": "execute",
            "params": {
                "command": command,
                "args": args,
                "timeout": 5
            },
            "id": 1
        }
        
        sock.sendall(json.dumps(request).encode())
        response = sock.recv(4096)
        result = json.loads(response.decode())
        
        sock.close()
        
        elapsed = time.perf_counter() - start
        return elapsed, result.get('result', {}).get('exit_code') == 0
    except Exception:
        elapsed = time.perf_counter() - start
        return elapsed, False

def bash_execute(command: str, args: List[str]) -> Tuple[float, bool]:
    """Execute command via bash -c and return time and success."""
    start = time.perf_counter()
    
    try:
        cmd = [command] + args
        result = subprocess.run(['bash', '-c', ' '.join(cmd)], 
                              capture_output=True, 
                              timeout=5)
        elapsed = time.perf_counter() - start
        return elapsed, result.returncode == 0
    except Exception:
        elapsed = time.perf_counter() - start
        return elapsed, False

def benchmark_sequential(count: int, iterations: int = 10) -> dict:
    """Benchmark sequential execution."""
    print(f"\nBenchmarking sequential execution (count={count}, iterations={iterations})")
    
    daemon_times = []
    bash_times = []
    
    for i in range(iterations):
        # Warmup
        daemon_execute("echo", ["warmup"])
        bash_execute("echo", ["warmup"])
        
        # Benchmark daemon
        start = time.perf_counter()
        for j in range(count):
            daemon_execute("echo", [str(j)])
        daemon_time = time.perf_counter() - start
        daemon_times.append(daemon_time)
        
        # Benchmark bash
        start = time.perf_counter()
        for j in range(count):
            bash_execute("echo", [str(j)])
        bash_time = time.perf_counter() - start
        bash_times.append(bash_time)
        
        print(f"  Iteration {i+1}/{iterations}: Daemon={daemon_time:.3f}s, Bash={bash_time:.3f}s")
    
    daemon_mean = statistics.mean(daemon_times)
    daemon_std = statistics.stdev(daemon_times) if len(daemon_times) > 1 else 0
    bash_mean = statistics.mean(bash_times)
    bash_std = statistics.stdev(bash_times) if len(bash_times) > 1 else 0
    speedup = bash_mean / daemon_mean if daemon_mean > 0 else 0
    
    return {
        'count': count,
        'daemon_mean': daemon_mean,
        'daemon_std': daemon_std,
        'bash_mean': bash_mean,
        'bash_std': bash_std,
        'speedup': speedup,
        'daemon_times': daemon_times,
        'bash_times': bash_times
    }

def main():
    """Run all benchmarks and save results."""
    print("=" * 80)
    print("Shell-Pool Daemon Empirical Benchmarks")
    print("=" * 80)
    
    results = {
        'sequential': []
    }
    
    # Sequential benchmarks
    for count in [10, 50, 100, 500, 1000]:
        result = benchmark_sequential(count, iterations=10)
        results['sequential'].append(result)
    
    # Print summary
    print("\n" + "=" * 80)
    print("SUMMARY")
    print("=" * 80)
    
    print("\nSequential Execution:")
    for r in results['sequential']:
        print(f"  {r['count']} commands: Daemon={r['daemon_mean']:.3f}s (±{r['daemon_std']:.3f}s), "
              f"Bash={r['bash_mean']:.3f}s (±{r['bash_std']:.3f}s), Speedup={r['speedup']:.2f}x")
    
    # Save results to JSON
    import json
    import os
    os.makedirs('assets', exist_ok=True)
    with open('assets/empirical_benchmark_results.json', 'w') as f:
        json.dump(results, f, indent=2)
    
    print("\nResults saved to assets/empirical_benchmark_results.json")
    print("=" * 80)

if __name__ == '__main__':
    main()
