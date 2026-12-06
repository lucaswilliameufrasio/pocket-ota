<?php

namespace App\Models;

use Illuminate\Database\Eloquent\Model;

class AppEntry extends Model
{
    protected $table = 'apps';

    protected $fillable = ['slug', 'name', 'platforms', 'channels'];

    protected $casts = [
        'platforms' => 'array',
        'channels' => 'array',
    ];

    public static function findBySlug(string $slug): ?self
    {
        return static::query()->where('slug', $slug)->first();
    }
}
