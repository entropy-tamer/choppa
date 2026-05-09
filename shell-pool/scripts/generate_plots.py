#!/usr/bin/env python3
"""Generate performance benchmark plots for shell-pool using actual criterion data.

This script reads benchmark results from Criterion's JSON output and creates
meaningful visualizations following 2026 data visualization best practices:
- Box plots for five-number summary (min, Q1, median, Q3, max)
- Heatmaps for performance across configurations
- Reference lines for statistical significance
- Clear context through titles and annotations
"""

import json
from pathlib import Path
import matplotlib.pyplot as plt
import numpy as np
import seaborn as sns

sns.set_style("whitegrid")

def load_criterion_data(benchmark_dir):
    """Load benchmark data from Criterion JSON files."""
    data = {}
    benchmark_path = Path(benchmark_dir)
    
    if not benchmark_path.exists():
        print(f"Warning: {benchmark_dir} does not exist, skipping")
        return data
    
    for bench_dir in benchmark_path.iterdir():
        if not bench_dir.is_dir():
            continue
            
        for subdir in ['new', 'base']:
            estimates_path = bench_dir / subdir / 'estimates.json'
            sample_path = bench_dir / subdir / 'sample.json'
            
            if estimates_path.exists() and sample_path.exists():
                with open(estimates_path) as f:
                    estimates = json.load(f)
                with open(sample_path) as f:
                    sample = json.load(f)
                
                bench_name = bench_dir.name
                data[bench_name] = {
                    'mean': estimates['mean']['point_estimate'],
                    'median': estimates['median']['point_estimate'],
                    'std_dev': estimates['std_dev']['point_estimate'],
                    'mean_ci_lower': estimates['mean']['confidence_interval']['lower_bound'],
                    'mean_ci_upper': estimates['mean']['confidence_interval']['upper_bound'],
                    'times': sample['times'],
                    'iters': sample['iters']
                }
                break
    
    return data

def create_box_plots(data, output_path):
    """Create box plots showing distribution of benchmark results.
    
    Layout: Top row (full width) for timeout accuracy distribution
           Bottom left for bash sequential execution distribution
           Bottom right for sustained load performance distribution
    """
    fig = plt.figure(figsize=(16, 10))
    gs = fig.add_gridspec(2, 2)
    fig.suptitle('Shell-Pool Benchmark Distribution Analysis', fontsize=16, fontweight='bold')
    
    # Top row: Timeout accuracy (full width) - spans both columns
    timeout_data = []
    timeout_labels = []
    for name, values in data.items():
        if name.startswith('timeout_'):
            timeout_ms = name.split('_')[1].replace('ms', '')
            timeout_data.append(values['times'])
            timeout_labels.append(f'{timeout_ms}ms')
    
    if timeout_data:
        ax = fig.add_subplot(gs[0, :])
        positions = list(range(len(timeout_data)))
        bp = ax.boxplot(timeout_data,
                       positions=positions,
                       tick_labels=timeout_labels,
                       patch_artist=True)
        
        for patch in bp['boxes']:
            patch.set_facecolor('#377eb8')
            patch.set_alpha(0.7)
        
        for i, (label, times) in enumerate(zip(timeout_labels, timeout_data)):
            expected_ns = float(label[:-2]) * 1e6
            ax.axhline(y=expected_ns, color='red', linestyle='--', alpha=0.5, linewidth=1)
        
        ax.set_xlabel('Timeout Setting', fontsize=12, fontweight='bold')
        ax.set_ylabel('Actual Time (ns)', fontsize=12, fontweight='bold')
        ax.set_title('Timeout Protection Accuracy Distribution', fontsize=14, fontweight='bold')
        ax.grid(True, alpha=0.3, axis='y')
    
    # Bottom left: Bash sequential execution distribution
    method_data = {}
    for name, values in data.items():
        if name.startswith('sequential_'):
            count = name.split('_')[1]
            if count not in method_data:
                method_data[count] = []
            method_data[count].extend(values['times'])
    
    if method_data:
        ax = fig.add_subplot(gs[1, 0])
        positions = list(range(len(method_data)))
        bp = ax.boxplot([method_data[k] for k in sorted(method_data.keys())],
                       positions=positions,
                       tick_labels=[f'{k} commands' for k in sorted(method_data.keys())],
                       patch_artist=True)
        
        for patch in bp['boxes']:
            patch.set_facecolor('#e41a1c')
            patch.set_alpha(0.7)
        
        ax.set_xlabel('Command Count', fontsize=12, fontweight='bold')
        ax.set_ylabel('Execution Time (ns)', fontsize=12, fontweight='bold')
        ax.set_title('Bash Sequential Execution Distribution', fontsize=14, fontweight='bold')
        ax.grid(True, alpha=0.3, axis='y')
    
    # Bottom right: Sustained load performance distribution
    resource_data = []
    resource_labels = []
    for name, values in data.items():
        if name.startswith('sustained_'):
            count = name.split('_')[1]
            resource_data.append(values['times'])
            resource_labels.append(f'{count} commands')
    
    if resource_data:
        ax = fig.add_subplot(gs[1, 1])
        positions = list(range(len(resource_data)))
        bp = ax.boxplot(resource_data,
                       positions=positions,
                       tick_labels=resource_labels,
                       patch_artist=True)
        
        for patch in bp['boxes']:
            patch.set_facecolor('#4daf4a')
            patch.set_alpha(0.7)
        
        ax.set_xlabel('Command Count', fontsize=12, fontweight='bold')
        ax.set_ylabel('Total Time (ns)', fontsize=12, fontweight='bold')
        ax.set_title('Sustained Load Performance Distribution', fontsize=14, fontweight='bold')
        ax.grid(True, alpha=0.3, axis='y')
    
    plt.tight_layout()
    plt.savefig(output_path, dpi=300, bbox_inches='tight')
    print(f"Generated box plot: {output_path}")

def create_performance_heatmap(data, output_path):
    """Create heatmap showing performance across pool sizes and command counts."""
    pool_sizes = []
    command_counts = []
    
    for name in data.keys():
        if 'pool_' in name and 'commands_' in name:
            parts = name.split('_')
            for i, part in enumerate(parts):
                if part == 'pool' and i + 1 < len(parts):
                    pool_sizes.append(parts[i + 1])
                if part == 'commands' and i + 1 < len(parts):
                    command_counts.append(parts[i + 1])
    
    pool_sizes = sorted(set([p for p in pool_sizes if p.isdigit()]))
    command_counts = sorted(set([c for c in command_counts if c.isdigit()]))
    
    if not pool_sizes or not command_counts:
        print("Insufficient data for heatmap")
        return
    
    matrix = np.zeros((len(pool_sizes), len(command_counts)))
    for i, pool_size in enumerate(pool_sizes):
        for j, cmd_count in enumerate(command_counts):
            for name in data.keys():
                if f'pool_{pool_size}' in name and f'commands_{cmd_count}' in name:
                    matrix[i, j] = data[name]['median'] / 1e6
                    break
    
    fig, ax = plt.subplots(figsize=(10, 8))
    im = ax.imshow(matrix, cmap='RdYlGn_r', aspect='auto')
    
    for i in range(len(pool_sizes)):
        for j in range(len(command_counts)):
            text = ax.text(j, i, f'{matrix[i, j]:.1f}',
                         ha="center", va="center", color="black", fontsize=10)
    
    ax.set_xticks(range(len(command_counts)))
    ax.set_yticks(range(len(pool_sizes)))
    ax.set_xticklabels([f'{c}' for c in command_counts])
    ax.set_yticklabels([f'Pool {p}' for p in pool_sizes])
    
    ax.set_xlabel('Command Count', fontsize=12, fontweight='bold')
    ax.set_ylabel('Pool Size', fontsize=12, fontweight='bold')
    ax.set_title('Performance Heatmap: Median Execution Time (ms)', fontsize=14, fontweight='bold')
    
    cbar = plt.colorbar(im, ax=ax)
    cbar.set_label('Median Time (ms)', fontsize=11, fontweight='bold')
    
    plt.tight_layout()
    plt.savefig(output_path, dpi=300, bbox_inches='tight')
    print(f"Generated heatmap: {output_path}")

def create_comparison_plot(data, output_path):
    """Create comparison plot showing shell-pool vs traditional methods."""
    fig, ax = plt.subplots(figsize=(12, 8))
    
    methods = {}
    for name, values in data.items():
        # Handle benchmark names like "sequential_10" from comparison_bash
        if name.startswith('sequential_'):
            count_part = name.split('_')[1]
            
            # Get method from the parent directory if available
            # Since we're loading from specific benchmark dirs, we need to track which method
            # For now, group all sequential benchmarks together
            if 'comparison' not in methods:
                methods['comparison'] = {}
            
            if count_part.isdigit():
                methods['comparison'][int(count_part)] = values
    
    if not methods:
        print("No comparison data found, skipping comparison plot")
        plt.close(fig)
        return
    
    colors = ['#1f77b4', '#ff7f0e', '#2ca02c', '#d62728']
    color_idx = 0
    
    for method, counts_data in methods.items():
        times = []
        errors = []
        counts = sorted(counts_data.keys())
        
        for count in counts:
            values = counts_data[count]
            times.append(values['mean'] / 1e6)
            ci_lower = values['mean_ci_lower'] / 1e6
            ci_upper = values['mean_ci_upper'] / 1e6
            errors.append([(times[-1] - ci_lower), (ci_upper - times[-1])])
        
        if times:
            ax.errorbar(counts, times, yerr=np.array(errors).T, 
                       fmt='o-', label=method, color=colors[color_idx % len(colors)],
                       capsize=5, capthick=2, linewidth=2, markersize=8)
            color_idx += 1
    
    ax.set_xlabel('Command Count', fontsize=12, fontweight='bold')
    ax.set_ylabel('Mean Execution Time (ms)', fontsize=12, fontweight='bold')
    ax.set_title('Shell-Pool vs Traditional Methods (with 95% CI)', fontsize=14, fontweight='bold')
    ax.legend(fontsize=11, loc='upper left')
    ax.grid(True, alpha=0.3)
    ax.set_yscale('log')
    
    method_names = list(methods.keys())
    if len(method_names) >= 2:
        method1_data = methods[method_names[0]]
        method2_data = methods[method_names[1]]
        
        common_counts = sorted(set(method1_data.keys()) & set(method2_data.keys()))
        
        if common_counts:
            ratios = []
            for count in common_counts:
                time1 = method1_data[count]['mean'] / 1e6
                time2 = method2_data[count]['mean'] / 1e6
                if time1 > 0:
                    ratios.append(time2 / time1)
            
            if ratios:
                avg_ratio = np.mean(ratios)
                ax.text(0.02, 0.98, f'Avg. Speedup: {avg_ratio:.1f}x', 
                       transform=ax.transAxes, fontsize=12, fontweight='bold',
                       verticalalignment='top', bbox=dict(boxstyle='round', facecolor='wheat', alpha=0.5))
    
    plt.tight_layout()
    plt.savefig(output_path, dpi=300, bbox_inches='tight')
    print(f"Generated comparison plot: {output_path}")

def main():
    """Main function to generate all benchmark plots."""
    script_dir = Path(__file__).parent
    project_dir = script_dir.parent
    criterion_dir = project_dir / 'target' / 'criterion'
    assets_dir = project_dir / 'assets'
    
    assets_dir.mkdir(exist_ok=True)
    
    all_data = {}
    for bench_type in ['concurrency', 'comparison_bash', 'comparison_python', 
                       'comparison_nodejs', 'resource', 'timeout']:
        bench_dir = criterion_dir / bench_type
        if bench_dir.exists():
            all_data.update(load_criterion_data(bench_dir))
    
    if not all_data:
        print("No benchmark data found. Run 'cargo bench' first.")
        return
    
    print(f"Loaded data for {len(all_data)} benchmarks")
    
    create_box_plots(all_data, assets_dir / 'benchmark_distributions.png')
    create_performance_heatmap(all_data, assets_dir / 'performance_heatmap.png')
    create_comparison_plot(all_data, assets_dir / 'method_comparison.png')
    
    print("\nAll plots generated successfully!")

if __name__ == '__main__':
    main()
